// The seL4 invocations the process manager makes (sys.rs), as plain C for
// Rust. Every call returns the seL4 error code (0 on success). The same
// shapes as runtime/open/sel4.c, whose page and table calls procmgr.rs and
// pool.rs were written against.
#include "tasks.h"
#include "mcs.h"

int pm_retype(unsigned untyped, unsigned type, unsigned bits, unsigned root, unsigned slot) {
  return seL4_Untyped_Retype(untyped, type, bits, root, 0, 0, slot, 1);
}
unsigned pm_object_type(unsigned which) {
  switch (which) {
  case 0: return seL4_UntypedObject;
  case 1: return seL4_TCBObject;
  case 2: return seL4_EndpointObject;
  case 3: return seL4_CapTableObject;
#if defined(__aarch64__)
  case 4: return seL4_ARM_VSpaceObject;
  case 5: return seL4_ARM_PageTableObject;
  case 6: return ~0u;
#else
  case 4: return seL4_ARM_PageDirectoryObject;
  case 5: return seL4_ARM_PageTableObject;
  case 6: return seL4_ARM_LargePageObject;
#endif
  case 7: return seL4_ARM_SmallPageObject;
  case 8: return seL4_NotificationObject;
#ifdef CONFIG_KERNEL_MCS
  case 9: return seL4_ReplyObject;
  case 10: return seL4_SchedContextObject;
#endif
  default: return ~0u;
  }
}
/* Read-only unless `writable`; Execute-Never unless `exec` (and never both). */
int pm_page_map(unsigned frame, unsigned pd, unsigned long va, int writable, int cached, int exec) {
  seL4_CapRights_t rights = writable ? seL4_AllRights : seL4_CanRead;
  unsigned attributes = cached ? seL4_ARM_Default_VMAttributes : 0;
  if (!exec || writable) attributes |= seL4_ARM_ExecuteNever;
  return seL4_ARM_Page_Map(frame, pd, va, rights, (seL4_ARM_VMAttributes)attributes);
}
int pm_page_unmap(unsigned frame) { return seL4_ARM_Page_Unmap(frame); }
int pm_page_unify(unsigned frame, unsigned bytes) { return seL4_ARM_Page_Unify_Instruction(frame, 0, bytes); }
int pm_pt_map(unsigned pt, unsigned pd, unsigned long va) {
  return seL4_ARM_PageTable_Map(pt, pd, va, seL4_ARM_Default_VMAttributes);
}
int pm_pt_unmap(unsigned pt) { return seL4_ARM_PageTable_Unmap(pt); }
int pm_asid_assign(unsigned pool, unsigned pd) { return seL4_ARM_ASIDPool_Assign(pool, pd); }
int pm_cnode_copy(unsigned root, unsigned dest, unsigned bits, unsigned src_root, unsigned src, unsigned src_bits) {
  return seL4_CNode_Copy(root, dest, bits, src_root, src, src_bits, seL4_AllRights);
}
/* `rights` is seL4_CapRights_t's word: write 1, read 2, grant 4, grant-reply 8. */
int pm_cnode_mint(unsigned root, unsigned dest, unsigned bits, unsigned src_root, unsigned src, unsigned src_bits,
                  unsigned rights, unsigned badge) {
  seL4_CapRights_t r = seL4_CapRights_new(rights >> 3 & 1, rights >> 2 & 1, rights >> 1 & 1, rights & 1);
  return seL4_CNode_Mint(root, dest, bits, src_root, src, src_bits, r, badge);
}
int pm_cnode_delete(unsigned root, unsigned slot, unsigned bits) { return seL4_CNode_Delete(root, slot, bits); }
int pm_cnode_revoke(unsigned root, unsigned slot, unsigned bits) { return seL4_CNode_Revoke(root, slot, bits); }
int pm_cnode_move(unsigned root, unsigned dest, unsigned bits, unsigned src, unsigned src_bits) {
  return seL4_CNode_Move(root, dest, bits, root, src, src_bits);
}
int pm_is_mcs(void) {
#ifdef CONFIG_KERNEL_MCS
  return 1;
#else
  return 0;
#endif
}
/* An app thread's spaces and, without MCS, its fault endpoint (named in the
   app's own CSpace), at the priority every process runs at. */
int pm_tcb_configure(unsigned tcb, unsigned fault_ep, unsigned cspace, unsigned cspace_bits, unsigned vspace,
                     unsigned authority, unsigned priority) {
  seL4_Word guard = seL4_CNode_CapData_new(0, seL4_WordBits - cspace_bits).words[0];
#ifdef CONFIG_KERNEL_MCS
  (void)fault_ep; (void)authority; (void)priority;
  return seL4_TCB_Configure(tcb, cspace, guard, vspace, 0, 0, seL4_CapNull);
#else
  int e = seL4_TCB_Configure(tcb, fault_ep, cspace, guard, vspace, 0, 0, seL4_CapNull);
  return e ? e : seL4_TCB_SetPriority(tcb, authority, priority);
#endif
}
void pm_yield(void) { seL4_Yield(); }
/* Signal a notification (an asynchronous job's end, step 2 of the split). */
void pm_signal(unsigned notification) { seL4_Signal(notification); }
