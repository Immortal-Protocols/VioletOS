//! Exercises the included Open Runtime ioctl with a trusted IPC recorder.
//! GPU binary validation is deliberately owned by the real service backend,
//! not by the client or this fake; these tests verify transport and authority.
use super::*;
use crate::open::gpu::Link;

const LOAD: u32 = 0xc010_568b;
const PLAY: u32 = 0xc050_568a;
#[derive(Default)]
struct Capture {
    approvals: Vec<Vec<u8>>,
    uploads: Vec<(u32, u32, Vec<u8>)>,
    draws: Vec<u32>,
    reply: Option<u32>,
    destroy_reply: Option<u32>,
    destroy_calls: Vec<u32>,
    reuse_handle: Option<u32>,
    pause_during_present: Option<usize>,
    handoffs: u32,
    #[cfg(w4_service)]
    world_layout: Option<crate::scenarios::gpu_mesh_layout::mesh::Layout>,
    mesh_calls: Vec<(u32,u32,u32,Vec<u8>)>,
}
struct UploadLink {
    inner: FakeGpuLink,
    capture: Rc<RefCell<Capture>>,
}
impl Link for UploadLink {
    fn probe(&mut self) -> bool {
        true
    }
    fn window(&mut self) -> &mut [u8] {
        self.inner.window()
    }
    fn target_gpu(&mut self, y0: u32, y1: u32) -> Option<usize> {
        self.inner.target_gpu(y0, y1)
    }
    fn wrote(&mut self, x0: u32, y0: u32, x1: u32, y1: u32) {
        self.capture.borrow_mut().handoffs+=1;
        self.inner.wrote(x0, y0, x1, y1)
    }
    fn show_gpu(&mut self) -> Option<u32> {
        self.inner.show_gpu()
    }
    fn call(&mut self, m: Message) -> Message {
        if m.op==proto::OP_VK_MESH_DATA {
            let offset=u32::from_le_bytes(self.inner.window[..4].try_into().unwrap());
            let data=&self.inner.window[8..8+m.arg as usize];
            #[cfg(w4_service)]
            if let Some(layout)=self.capture.borrow().world_layout {
                if !layout.accepts(offset,data){return Message::error(INVALID);}
            }
            self.capture.borrow_mut().mesh_calls.push((m.key,m.value,offset,data.to_vec()));
            return Message::new(OK,m.value,m.arg)
        }

        if m.op==proto::OP_3D_CREATE_TARGET{if let Some(handle)=self.capture.borrow_mut().reuse_handle.take(){self.inner.state.borrow_mut().next_handle=handle;}}
        if m.op==proto::OP_3D_DESTROY_CLIENT{let mut c=self.capture.borrow_mut();c.destroy_calls.push(m.key);if let Some(error)=c.destroy_reply{return Message::error(error)}}
        if m.op==proto::OP_3D_PRESENT_TARGET{let reply=self.inner.call(m);if let Some(owner)=self.capture.borrow_mut().pause_during_present.take(){gpu::suspend_owner(owner);}return reply;}
        if m.op == proto::OP_VK_PAIR_KEY {
            assert_eq!(m.arg, 65);
            self.capture.borrow_mut().approvals.push(self.inner.window[..65].to_vec());
            return Message::new(OK, m.key, 0);
        }
        if m.op == proto::OP_VK_LOAD_PROGRAM {
            assert!((1..=65536).contains(&m.arg));
            assert_eq!(
                self.inner
                    .state
                    .borrow()
                    .handles
                    .get(&m.value)
                    .unwrap()
                    .owner(),
                m.key
            );
            let bytes = self.inner.window[..m.arg as usize].to_vec();
            let mut capture = self.capture.borrow_mut();
            capture.uploads.push((m.key, m.value, bytes));
            if let Some(code) = capture.reply {
                return Message::error(code);
            }
            return Message::new(OK, m.value, m.arg);
        }
        if m.op == proto::OP_VK_PLAY {
            assert_eq!(
                self.inner
                    .state
                    .borrow()
                    .handles
                    .get(&m.value)
                    .unwrap()
                    .owner(),
                m.key
            );
            self.capture.borrow_mut().draws.push(m.arg);
            return Message::new(OK, 1, 0xff00_0000);
        }
        self.inner.call(m)
    }
}
fn setup() -> (World, usize, i32, u32, Rc<RefCell<Capture>>) {
    let mut w = World::boot(Image::new());
    w.install("uploader", "");
    let capture = Rc::new(RefCell::new(Capture::default()));
    let link = UploadLink {
        inner: FakeGpuLink {
            state: Rc::new(RefCell::new(FakeGpuState::new())),
            window: vec![0; 65536],
            wrote_rect: None,
        },
        capture: capture.clone(),
    };
    assert!(gpu::host::set(Box::new(link)));
    let app = w.open_app("uploader");
    let fd = w.app(app).open("/dev/violet/gpu", O_RDWR).unwrap();
    let target = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget {
            width: 192,
            height: 384,
            flags: 0,
            handle_out: 0,
        },
    )
    .unwrap()
    .handle_out;
    (w, app, fd, target, capture)
}
fn request(
    w: &mut World,
    app: usize,
    fd: i32,
    target: u32,
    len: u32,
    addr: u64,
) -> Result<i32, i32> {
    let mut bytes = [0u8; 16];
    bytes[..4].copy_from_slice(&target.to_le_bytes());
    bytes[4..8].copy_from_slice(&len.to_le_bytes());
    bytes[8..].copy_from_slice(&addr.to_le_bytes());
    let header = w.app(app).sp() - 0x400;
    w.app(app).write_mem(header, &bytes);
    w.app(app).ioctl(fd, LOAD, header)
}
#[test]
fn program_upload_snapshots_exact_bytes_and_uses_trusted_identity() {
    let (mut w, app, fd, target, capture) = setup();
    let addr = w.app(app).mmap(0, 65536, 3, 0x22, -1).unwrap();
    let bytes = (0..65536).map(|n| (n * 37) as u8).collect::<Vec<_>>();
    w.app(app).write_mem(addr, &bytes);
    assert!(request(&mut w, app, fd, target, 1, addr as u64).is_ok());
    assert!(request(&mut w, app, fd, target, 65536, addr as u64).is_ok());
    w.app(app).write_mem(addr, &vec![0x77; 65536]);
    let captured = capture.borrow();
    assert_eq!(captured.uploads.len(), 2);
    assert_eq!(captured.uploads[0], (1, target, vec![bytes[0]]));
    assert_eq!(captured.uploads[1], (1, target, bytes));
}
#[test]
fn a_grant_only_reaches_the_gpu_for_its_pairing_even_on_full_window_loads() {
    let (mut w, app, fd, target, seen) = setup();
    let addr = w.app(app).mmap(0, 65536, 3, 0x22, -1).unwrap();
    let bytes = vec![0xeb; 65536];
    w.app(app).write_mem(addr, &bytes);
    let peer = "a".repeat(64);
    let epoch = "b".repeat(32);
    let point = [4; 65];
    let mut record = format!("{peer}{epoch}").into_bytes();
    record.extend_from_slice(&point);
    *w.rt.fs.writable("/data/.game-key", true, true, 0).unwrap() = record;
    let mut load = |generation: &str, expected| {
        *w.rt.fs.writable("/data/agent", true, true, 0).unwrap() =
            format!("peer {peer}\npairing {generation}\n").into_bytes();
        request(&mut w, app, fd, target, 65536, addr as u64).unwrap();
        assert_eq!(seen.borrow().approvals.len(), expected);
        assert_eq!(seen.borrow().uploads.last().unwrap().2, bytes);
    };
    load(&"c".repeat(32), 0);
    load(&epoch, 1);
    load(&"d".repeat(32), 1);
    assert_eq!(seen.borrow().approvals[0], point);
}

#[test]
fn program_upload_rejects_lengths_bad_pointers_wrong_owner_and_target_shape() {
    let (mut w, app, fd, target, capture) = setup();
    for len in [0, 65537, u32::MAX] {
        assert_eq!(request(&mut w, app, fd, target, len, 0), Err(EINVAL));
    }
    for addr in [0, u64::MAX, 0xffff_ffff_0000_0000] {
        assert_eq!(request(&mut w, app, fd, target, 64, addr), Err(EFAULT));
    }
    assert_eq!(request(&mut w, app, fd, u32::MAX, 1, 0), Err(EACCES));
    let other_fd = w.app(app).open("/dev/violet/gpu", O_RDWR).unwrap();
    assert_eq!(request(&mut w, app, other_fd, target, 1, 0), Err(EACCES));
    let wrong = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_TARGET,
        &proto::Gpu3dCreateTarget {
            width: 192,
            height: 385,
            flags: 0,
            handle_out: 0,
        },
    )
    .unwrap()
    .handle_out;
    assert_eq!(request(&mut w, app, fd, wrong, 1, 0), Err(EINVAL));
    let buffer = ioctl_struct(
        &mut w.app(app),
        fd,
        VIOLET_GPU_IOC_CREATE_BUF,
        &proto::Gpu3dCreateBuf {
            size: 4096,
            usage: proto::BUF_USAGE_VERTEX,
            ..Default::default()
        },
    )
    .unwrap()
    .handle_out;
    assert_eq!(request(&mut w, app, fd, buffer, 1, 0), Err(EINVAL));
    assert_eq!(w.app(app).ioctl(fd, LOAD, 0), Err(EFAULT));
    assert!(capture.borrow().uploads.is_empty());
}
#[test]
fn program_upload_surfaces_backend_errors_and_accepts_app_pipeline_five() {
    let (mut w, app, fd, target, capture) = setup();
    let addr = w.app(app).mmap(0, 4096, 3, 0x22, -1).unwrap();
    w.app(app).write_mem(addr, &[1, 2, 3]);
    for (code, errno) in [
        (INVALID, EINVAL),
        (DENIED, EACCES),
        (BUSY, EBUSY),
        (crate::protocol::OFFLINE, ENODEV),
    ] {
        capture.borrow_mut().reply = Some(code);
        assert_eq!(request(&mut w, app, fd, target, 3, addr as u64), Err(errno));
    }
    let mut draw = [0u8; 80];
    draw[..4].copy_from_slice(&target.to_le_bytes());
    draw[4..8].copy_from_slice(&5u32.to_le_bytes());
    let header = w.app(app).sp() - 0x400;
    w.app(app).write_mem(header, &draw);
    assert!(w.app(app).ioctl(fd, PLAY, header).is_ok());
    assert_eq!(capture.borrow().draws, vec![5]);
    draw[4..8].copy_from_slice(&6u32.to_le_bytes());
    w.app(app).write_mem(header, &draw);
    assert!(w.app(app).ioctl(fd, PLAY, header).is_ok());
    assert_eq!(capture.borrow().draws, vec![5, 6]);
    draw[4..8].copy_from_slice(&7u32.to_le_bytes());
    w.app(app).write_mem(header, &draw);
    assert_eq!(w.app(app).ioctl(fd, PLAY, header), Err(EINVAL));
    assert_eq!(
        w.app(app).ioctl(fd, LOAD ^ 0x4000_0000, header),
        Err(ENOTTY)
    );
}

#[test]
fn signed_session_failed_retirement_reopen_and_reused_target_do_not_revive_old_fd(){
 let(mut w,app,fd,target,capture)=setup();let ptr=w.app(app).mmap(0,4096,3,0x22,-1).unwrap();w.app(app).write_mem(ptr,&[1;16]);assert!(request(&mut w,app,fd,target,16,ptr as u64).is_ok());
 capture.borrow_mut().destroy_reply=Some(BUSY);w.rt.set_foreground(None);w.rt.set_foreground(Some(app));
 let mut draw=[0u8;80];draw[..4].copy_from_slice(&target.to_le_bytes());draw[4..8].copy_from_slice(&6u32.to_le_bytes());let header=w.app(app).sp()-0x500;w.app(app).write_mem(header,&draw);assert_eq!(w.app(app).ioctl(fd,PLAY,header),Err(ENODEV));assert!(capture.borrow().draws.is_empty());
 // A failed cleanup is retained and retried. New opens never reuse client1.
 capture.borrow_mut().destroy_reply=None;gpu::retry_retirements();capture.borrow_mut().reuse_handle=Some(target);let fresh=w.app(app).open("/dev/violet/gpu",O_RDWR).unwrap();let new_target=ioctl_struct(&mut w.app(app),fresh,VIOLET_GPU_IOC_CREATE_TARGET,&proto::Gpu3dCreateTarget{width:192,height:384,flags:0,handle_out:0}).unwrap().handle_out;assert_eq!(new_target,target);
 assert!(request(&mut w,app,fresh,new_target,16,ptr as u64).is_ok());assert_eq!(capture.borrow().uploads.last().unwrap().0,2);
 // Cleanup of the retained revoked descriptor is local, never destroys the
 // new owner's coincident numeric target. Fresh fd still renders correctly.
 assert!(ioctl_struct(&mut w.app(app),fd,VIOLET_GPU_IOC_DESTROY,&proto::Gpu3dDestroy{handle:target,..Default::default()}).is_ok());assert_eq!(w.app(app).ioctl(fd,PLAY,header),Err(ENODEV));assert!(w.app(app).ioctl(fresh,PLAY,header).is_ok());assert_eq!(capture.borrow().draws,vec![6]);
 w.app(app).close(fd).unwrap();assert!(w.app(app).ioctl(fresh,PLAY,header).is_ok());
}
#[test]
fn completion_after_focus_revocation_never_hands_off_scanout(){
 let(mut w,app,fd,target,capture)=setup();capture.borrow_mut().pause_during_present=Some(app);
 let result=ioctl_struct(&mut w.app(app),fd,VIOLET_GPU_IOC_PRESENT,&proto::Gpu3dPresent{target,y:0,h:384,flags:0});assert_eq!(result.err().unwrap(),crate::open::syscall::EAGAIN);assert_eq!(capture.borrow().handoffs,0);
}

fn mesh_request(w:&mut World,app:usize,fd:i32,target:u32,source:u32)->Result<i32,i32>{
 let mut header=[0u8;24];header[..4].copy_from_slice(&target.to_le_bytes());header[8..12].copy_from_slice(&4u32.to_le_bytes());header[16..].copy_from_slice(&(source as u64).to_le_bytes());let at=w.app(app).sp()-0x600;w.app(app).write_mem(at,&header);w.app(app).ioctl(fd,0xc018_568c,at)
}
#[test]
fn cold_relaunch_reuses_app_slot_without_inheriting_paused_gpu_owner(){
 let(mut w,app,fd,target,capture)=setup();let source=w.app(app).mmap(0,4096,3,0x22,-1).unwrap();w.app(app).write_mem(source,&[7;16]);assert!(request(&mut w,app,fd,target,16,source as u64).is_ok());w.rt.set_foreground(None);w.rt.end(app,0);
 let again=w.start("/apps/uploader",None).unwrap();assert_eq!(again,app);
 // Cold launch can publish foreground before its first FOCUS_GAINED event.
 // Use actual shipped GPU open/ioctl, not an explicit resume-owner shortcut.
 w.rt.foreground=Some(again);let fresh=w.app(again).open("/dev/violet/gpu",O_RDWR).unwrap();let target=ioctl_struct(&mut w.app(again),fresh,VIOLET_GPU_IOC_CREATE_TARGET,&proto::Gpu3dCreateTarget{width:192,height:384,flags:0,handle_out:0}).unwrap().handle_out;let source=w.app(again).mmap(0,4096,3,0x22,-1).unwrap();w.app(again).write_mem(source,&[9;16]);assert!(mesh_request(&mut w,again,fresh,target,source).is_ok());assert_eq!(capture.borrow().mesh_calls.last().unwrap().0,2);assert!(request(&mut w,again,fresh,target,16,source as u64).is_ok());
}
#[test]
fn never_focused_background_fd_cannot_stage_or_install_vulkan_program(){
 let(mut w,front,_fd,_target,capture)=setup();w.install("background-uploader","");let bg=w.start("/apps/background-uploader",None).unwrap();assert_ne!(bg,front);let fd=w.app(bg).open("/dev/violet/gpu",O_RDWR).unwrap();let target=ioctl_struct(&mut w.app(bg),fd,VIOLET_GPU_IOC_CREATE_TARGET,&proto::Gpu3dCreateTarget{width:192,height:384,flags:0,handle_out:0}).unwrap().handle_out;let source=w.app(bg).mmap(0,4096,3,0x22,-1).unwrap();w.app(bg).write_mem(source,&[3;16]);assert_eq!(mesh_request(&mut w,bg,fd,target,source),Err(crate::open::syscall::EAGAIN));assert_eq!(request(&mut w,bg,fd,target,16,source as u64),Err(crate::open::syscall::EAGAIN));assert!(capture.borrow().mesh_calls.is_empty());assert!(capture.borrow().uploads.is_empty());
}

#[cfg(w4_service)]
#[path = "../../../targets/moto-g-play-2024/gpu_mesh_signature.rs"]
mod restricted_signature;
#[cfg(w4_service)]
#[test]
fn world_real_signature_parser_and_runtime_transport_with_full_mesh_records(){
    use crate::scenarios::gpu_mesh_layout::mesh::Layout;
    let path=std::path::PathBuf::from(std::env::var("W4_SERVICE_FIXTURE").unwrap());
    let signed=std::fs::read(path.join("program.vkm")).unwrap();
    let public:[u8;65]=std::fs::read(path.join("compiler-public.bin")).unwrap().try_into().unwrap();
    let payload=restricted_signature::verified(&signed,&public).unwrap();
    let(layout,_)=Layout::decode(payload,720,1528).unwrap();
    for at in [0,8,24,32,63,64,120,signed.len()-65,signed.len()-1] {
        let mut bad=signed.clone();bad[at]^=1;assert!(restricted_signature::verified(&bad,&public).is_none());
    }
    let mut wrong=public;wrong[1]^=1;assert!(restricted_signature::verified(&signed,&wrong).is_none());
    let(mut w,app,fd,target,capture)=setup();capture.borrow_mut().world_layout=Some(layout);
    // Exercise the actual shipped ioctl using application address-space reads
    // and IPC snapshots, then the actual shipped service typed validator.
    let source=w.app(app).mmap(0,2*1024*1024,3,0x22,-1).unwrap();
    for (slot,len) in [(0,1048576),(1,196608),(2,32768),(3,928),(4,262144),(5,960)] {
        let data=vec![0;len];w.app(app).write_mem(source,&data);
        let mut header=[0u8;24];header[..4].copy_from_slice(&target.to_le_bytes());header[4..8].copy_from_slice(&layout.uploads[slot].start.to_le_bytes());header[8..12].copy_from_slice(&(len as u32).to_le_bytes());header[16..].copy_from_slice(&(source as u64).to_le_bytes());
        let at=w.app(app).sp()-0x700;w.app(app).write_mem(at,&header);let before=capture.borrow().mesh_calls.len();assert!(w.app(app).ioctl(fd,0xc018_568c,at).is_ok());
        let c=capture.borrow();let chunks=&c.mesh_calls[before..];assert_eq!(chunks.iter().map(|r|r.3.len()).sum::<usize>(),len);
        let mut next=layout.uploads[slot].start;
        for (client,handle,address,bytes) in chunks{assert_eq!((*client,*handle),(1,target));assert_eq!(*address,next);assert!(layout.accepts(*address,bytes));next+=bytes.len() as u32;}
    }
    let mut bad=[0u8;32];bad[..4].copy_from_slice(&f32::NAN.to_le_bytes());w.app(app).write_mem(source,&bad);
    let mut header=[0u8;24];header[..4].copy_from_slice(&target.to_le_bytes());header[4..8].copy_from_slice(&layout.uploads[0].start.to_le_bytes());header[8..12].copy_from_slice(&32u32.to_le_bytes());header[16..].copy_from_slice(&(source as u64).to_le_bytes());let at=w.app(app).sp()-0x700;w.app(app).write_mem(at,&header);
    let before=capture.borrow().mesh_calls.len();assert_eq!(w.app(app).ioctl(fd,0xc018_568c,at),Err(EINVAL));assert_eq!(capture.borrow().mesh_calls.len(),before);
    w.rt.set_foreground(None);assert_eq!(w.app(app).ioctl(fd,0xc018_568c,at),Err(crate::open::syscall::EAGAIN));
}
