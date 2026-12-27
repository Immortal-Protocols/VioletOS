"""Host-only screenshot transport, exact firmware branch and privacy tests. No USB."""
from pathlib import Path
import os,subprocess,tempfile,unittest

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[1]

def block(text,marker):
 start=text.index(marker);opening=text.index('{',start);depth=1;end=opening+1
 while depth:
  depth+=(text[end]=='{')-(text[end]=='}');end+=1
 return text[start:end]

class ScreenshotTests(unittest.TestCase):
 def test_real_host_transport_never_accepts_old_half_frame(self):
  with tempfile.TemporaryDirectory() as tmp:
   d=Path(tmp)
   helper=block((HERE/'fogona_host.c').read_text(),'static int screenshot(')
   c=r'''
#include <stdint.h>
#include <stdio.h>
#include <stddef.h>
typedef struct libusb_device_handle libusb_device_handle;
enum{LIBUSB_ERROR_IO=-1,LIBUSB_ERROR_PIPE=-9};
#define LIBUSB_CALL
int fake_control_transfer(libusb_device_handle*,uint8_t,uint8_t,uint16_t,uint16_t,unsigned char*,uint16_t,unsigned);
#define libusb_control_transfer fake_control_transfer
HOST_HELPER
#include <assert.h>
static unsigned calls,mode;static int full;
int LIBUSB_CALL fake_control_transfer(libusb_device_handle*h,uint8_t type,uint8_t req,uint16_t y,uint16_t index,unsigned char*data,uint16_t len,unsigned timeout){
 (void)h;(void)timeout;assert(type==0xc0&&req==0x55);assert(index==(unsigned)full);assert(len==(full?2160:1080));assert(y==calls*(full?1:2));calls++;
 if(mode==1)return 1080;if(mode==2)return LIBUSB_ERROR_PIPE;
 for(unsigned x=0;x<len/3;x++){unsigned col=x*(full?1:2);data[x*3]=col;data[x*3+1]=y;data[x*3+2]=col^y;}return len;
}
int main(int argc,char**argv){
 assert(argc==2);char path[1024];
 full=1;snprintf(path,sizeof path,"%s/full.ppm",argv[1]);assert(screenshot(NULL,path,full)==0&&calls==1600);
 full=0;calls=0;snprintf(path,sizeof path,"%s/half.ppm",argv[1]);assert(screenshot(NULL,path,full)==0&&calls==800);
 full=1;calls=0;mode=1;snprintf(path,sizeof path,"%s/old.ppm",argv[1]);assert(screenshot(NULL,path,full)==LIBUSB_ERROR_IO&&calls==1);
 calls=0;mode=2;snprintf(path,sizeof path,"%s/private.ppm",argv[1]);assert(screenshot(NULL,path,full)==LIBUSB_ERROR_PIPE&&calls==1);
}
'''.replace('HOST_HELPER',helper)
   (d/'host.c').write_text(c)
   subprocess.run([os.environ.get('CC') or 'cc','-O2',str(d/'host.c'),'-o',str(d/'host')],check=True)
   subprocess.run([str(d/'host'),str(d)],check=True)
   for name,w,h,step in [('full',720,1600,1),('half',360,800,2)]:
    magic,dim,maxv,rgb=(d/(name+'.ppm')).read_bytes().split(b'\n',3)
    self.assertEqual((magic,dim,maxv),(b'P6',f'{w} {h}'.encode(),b'255'));self.assertEqual(len(rgb),w*h*3)
    for x,y in [(0,0),(1,1),(w-1,h-1)]:
     xx,yy=x*step,y*step;off=(y*w+x)*3
     self.assertEqual(rgb[off:off+3],bytes((xx&255,yy&255,(xx^yy)&255)))
   self.assertFalse((d/'old.ppm').exists());self.assertFalse((d/'private.ppm').exists())

 def test_shipped_supervisor_row_bounds_overlay_and_privacy(self):
  text=(HERE/'fogona_supervisor.h').read_text();branch=block(text,'if (bReq == 0x55)')
  # Firmware VAs are 32-bit; use full-width addresses for owned host arrays.
  branch=branch.replace('unsigned fb_va =','unsigned long fb_va =')
  self.assertIn('256u + 720u * 3u <= FG_BULK_TRBS',text)
  self.assertIn('fg_usb_may(bmReq, bReq, wVal, word, FG_USB_TEST_IMAGE) == FG_USB_REFUSE',text)
  c=r'''
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include "USB_ACCESS"
enum{FG_BULK_TRBS=0xf00};
_Static_assert(256+720*3<=FG_BULK_TRBS,"EP0 bounds");
static unsigned fb[720*1600],app[1<<22],regs[128],ctl[128],dma[128],status[452];
#define FG_VA_FB_TOP ((unsigned long)fb)
#define FG_VA_FB1_TOP ((unsigned long)fb)
#define FG_VA_OPEN_SURF_BASE ((unsigned long)app)
#define FG_VA_MDSS_VIG0 ((unsigned long)regs)
#define FG_VA_MDSS_CTL0 ((unsigned long)ctl)
#define FG_VA_MDSS_DMA0_RO ((unsigned long)dma)
#define FG_PA_FB 0xf0000000u
#define FG_PA_FB1 0xf0800000u
static unsigned char ep0[4096];static volatile unsigned char*fg_ep0_data_buf=ep0+256;
static unsigned long fg_pa_ep0=0x10000000;
static unsigned fg_fb_top_mapped=1,fg_fb1_top_mapped,fg_mdss_root_mapped,fg_open_surf_mapped,fg_disp_status_mapped,fg_mdss_ro_mapped;
static unsigned*fg_disp_status=status;
static unsigned fg_ep0_tx_len,fg_ep0_state,stalled,transferred,words[2],reads;
static unsigned fg_usb_word(void){return words[reads++?1:0];}
static bool fg_usb_allows(unsigned a,unsigned b,unsigned c,unsigned d){return fg_usb_may(a,b,c,d,FG_USB_TEST_IMAGE)==FG_USB_YES;}
static void fg_ep0_stall_and_restart(void){stalled++;}
static void fg_ep0_trb(unsigned ep,unsigned long pa,unsigned len,unsigned type){assert(ep==1&&pa==fg_pa_ep0+256&&type==5);transferred=len;}
static void request(unsigned bmReq,unsigned bReq,unsigned wVal,unsigned wIdx,unsigned wLen){
 unsigned word=fg_usb_word();
 if(fg_usb_may(bmReq,bReq,wVal,word,FG_USB_TEST_IMAGE)==FG_USB_REFUSE){fg_ep0_stall_and_restart();return;}
 BRANCH
}
static void reset(unsigned first,unsigned next){memset(ep0,0xa5,sizeof ep0);fg_ep0_tx_len=stalled=transferred=reads=0;words[0]=first;words[1]=next;}
int main(void){
 unsigned allowed=FG_USB_TAG|FG_USB_ON|FG_USB_UNLOCKED|FG_USB_CLEAR;
 for(unsigned y=0;y<1600;y++)for(unsigned x=0;x<720;x++)fb[y*720+x]=0xff000000|((x&255)<<16)|((y&255)<<8)|((x^y)&255);
 reset(allowed,allowed);request(0xc0,0x55,1599,1,2160);assert(!stalled&&transferred==2160&&fg_ep0_tx_len==2160);
 assert(ep0[256+719*3]==(719&255)&&ep0[256+719*3+1]==(1599&255));
 for(unsigned i=256+2160;i<4096;i++)assert(ep0[i]==0xa5);
 reset(allowed,allowed);request(0xc0,0x55,3,0,2160);assert(!stalled&&transferred==1080&&ep0[259]==2&&ep0[260]==3);
 for(unsigned i=0;i<2;i++){reset(allowed,allowed);request(0xc0,0x55,0,i?2:1,i?2160:1080);assert(stalled&&!transferred);}
 reset(allowed,allowed);request(0xc0,0x55,1600,1,2160);assert(!transferred);
 for(unsigned bits=0;bits<8;bits++){if(bits==7)continue;unsigned word=FG_USB_TAG|bits;reset(word,word);request(0xc0,0x55,0,1,2160);assert(stalled&&!transferred&&ep0[256]==0xa5);}
 reset(allowed,allowed&~FG_USB_CLEAR);request(0xc0,0x55,0,1,2160);assert(stalled&&!transferred);for(unsigned i=0;i<2160;i++)assert(ep0[256+i]==0);
 fg_open_surf_mapped=3;fg_mdss_root_mapped=fg_disp_status_mapped=fg_mdss_ro_mapped=1;
 for(unsigned n=0;n<3;n++){unsigned at=n==0?0x600:n==1?0x600600:0xb00600;
 regs[0x14/4]=0xd6000000+at;regs[0x10/4]=0;status[2]=128;dma[0x10/4]=0;dma[0x0c/4]=1600u<<16;dma[0x14/4]=FG_PA_FB;
 for(unsigned x=0;x<720;x++){app[at/4+5*720+x]=0xff112233;fb[5*720+x]=0x80a0b0c0;}
 reset(allowed,allowed);request(0xc0,0x55,5,1,2160);assert(transferred==2160);
 unsigned r=(0xa0*128+0x11*127+127)/255,g=(0xb0*128+0x22*127+127)/255,b=(0xc0*128+0x33*127+127)/255;
 for(unsigned x=0;x<720;x++){assert(ep0[256+3*x]==r);assert(ep0[257+3*x]==g);assert(ep0[258+3*x]==b);}
 memset(app,0,sizeof app);}
}
'''.replace('USB_ACCESS',str(HERE/'usb_access.h')).replace('BRANCH',branch)
  with tempfile.TemporaryDirectory() as tmp:
   d=Path(tmp);(d/'supervisor.c').write_text(c)
   subprocess.run([os.environ.get('CC') or 'cc','-O2','-fsanitize=address,undefined',str(d/'supervisor.c'),'-o',str(d/'supervisor')],check=True)
   subprocess.run([str(d/'supervisor')],check=True)

if __name__=='__main__':unittest.main()
