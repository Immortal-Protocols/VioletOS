"""Formal capability-graph data model for seL4 AArch64 verification."""
from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum, IntFlag
from typing import Dict, FrozenSet, List, Optional, Set, Tuple


class Rights(IntFlag):
    """Exact seL4_CapRights_t bitmask (write=1, read=2, grant=4, grant_reply=8)."""

    NONE = 0
    WRITE = 1
    READ = 2
    GRANT = 4
    GRANT_REPLY = 8

    READ_WRITE = READ | WRITE
    SEND_CALL = WRITE | GRANT_REPLY
    ALL = READ | WRITE | GRANT | GRANT_REPLY

    @classmethod
    def from_sel4_new(
        cls,
        grant_reply: int,
        grant: int,
        read: int,
        write: int,
    ) -> "Rights":
        """Matches seL4_CapRights_new(allowGrantReply, allowGrant, allowRead, allowWrite)."""
        r = cls.NONE
        if grant_reply:
            r |= cls.GRANT_REPLY
        if grant:
            r |= cls.GRANT
        if read:
            r |= cls.READ
        if write:
            r |= cls.WRITE
        return r

    def to_short_list(self) -> List[str]:
        out: List[str] = []
        if self & Rights.READ:
            out.append("R")
        if self & Rights.WRITE:
            out.append("W")
        if self & Rights.GRANT:
            out.append("G")
        if self & Rights.GRANT_REPLY:
            out.append("GReply")
        return out

    def format_rights(self) -> str:
        parts = self.to_short_list()
        return "|".join(parts) if parts else "None"


class ObjectKind(str, Enum):
    """seL4 kernel object categories modeled in the capability graph."""

    FRAME = "frame"
    DEVICE_MMIO = "device_mmio"
    UNTYPED = "untyped"
    ENDPOINT = "endpoint"
    NOTIFICATION = "notification"
    CNODE = "cnode"
    VSPACE = "vspace"
    TCB = "tcb"
    IRQ_HANDLER = "irq_handler"
    SMC = "smc"
    ASID_POOL = "asid_pool"
    SCHED_CONTROL = "sched_control"
    REPLY = "reply"


@dataclass(frozen=True)
class CapObject:
    """A kernel object or contiguous physical memory region in the capability graph."""

    obj_id: str
    kind: ObjectKind
    name: str
    paddr: Optional[int] = None
    size_bytes: Optional[int] = None
    size_bits: Optional[int] = None
    owner_hint: Optional[str] = None
    source: str = ""
    tags: FrozenSet[str] = field(default_factory=frozenset)
    is_device: bool = False

    def paddr_end(self) -> Optional[int]:
        if self.paddr is None or self.size_bytes is None:
            return None
        return self.paddr + self.size_bytes

    def overlaps_pa(self, pa: int, size: int = 4096) -> bool:
        if self.paddr is None or self.size_bytes is None:
            return False
        return self.paddr < pa + size and pa < self.paddr + self.size_bytes


@dataclass(frozen=True)
class CapEdge:
    """A single capability held by a subject (component) to a kernel object."""

    subject: str
    obj_id: str
    rights: Rights
    mechanism: str  # "page_map", "cnode_mint", "cnode_copy", "cnode_move", "bound_ntfn", "root_cap", "dynamic_model"
    slot: Optional[int] = None
    badge: Optional[int] = None
    vaddr: Optional[int] = None
    cached: Optional[bool] = None
    executable: Optional[bool] = None
    source: str = ""
    note: str = ""

    def effective_page_rights(self) -> Rights:
        """On seL4 ARM frames, only Read and Write apply."""
        return self.rights & Rights.READ_WRITE


@dataclass(frozen=True)
class Component:
    """A protection domain (seL4 component / process)."""

    name: str
    proc_id: Optional[int]
    trusted: bool
    cnode_id: str
    vspace_id: str
    tcb_id: str
    cnode_bits: int = 5
    bound_notification: Optional[str] = None
    conditional: Optional[str] = None
    dynamic: bool = False
    source: str = ""


@dataclass(frozen=True)
class DynamicNote:
    """Explicit documentation of conditional or runtime-dynamic wiring."""

    category: str
    subject: str
    summary: str
    source: str


@dataclass
class CapGraph:
    """Complete extracted seL4 capability graph for a Fogona configuration."""

    target: str
    features: Dict[str, int]
    components: Dict[str, Component] = field(default_factory=dict)
    objects: Dict[str, CapObject] = field(default_factory=dict)
    edges: List[CapEdge] = field(default_factory=list)
    constants: Dict[str, int] = field(default_factory=dict)
    dynamic_notes: List[DynamicNote] = field(default_factory=list)
    source_hashes: Dict[str, str] = field(default_factory=dict)
    warnings: List[str] = field(default_factory=list)

    def add_component(self, comp: Component) -> None:
        self.components[comp.name] = comp

    def add_object(self, obj: CapObject) -> CapObject:
        if obj.obj_id in self.objects:
            existing = self.objects[obj.obj_id]
            merged_tags = existing.tags | obj.tags
            if merged_tags != existing.tags:
                obj = CapObject(
                    obj_id=existing.obj_id,
                    kind=existing.kind,
                    name=existing.name,
                    paddr=existing.paddr if existing.paddr is not None else obj.paddr,
                    size_bytes=existing.size_bytes if existing.size_bytes is not None else obj.size_bytes,
                    size_bits=existing.size_bits if existing.size_bits is not None else obj.size_bits,
                    owner_hint=existing.owner_hint or obj.owner_hint,
                    source=existing.source or obj.source,
                    tags=merged_tags,
                    is_device=existing.is_device or obj.is_device,
                )
                self.objects[obj.obj_id] = obj
            return self.objects[obj.obj_id]
        self.objects[obj.obj_id] = obj
        return obj

    def add_edge(self, edge: CapEdge) -> None:
        self.edges.append(edge)

    def remove_edges(
        self,
        *,
        subject: Optional[str] = None,
        obj_id: Optional[str] = None,
        mechanism: Optional[str] = None,
    ) -> int:
        before = len(self.edges)
        self.edges = [
            e
            for e in self.edges
            if not (
                (subject is None or e.subject == subject)
                and (obj_id is None or e.obj_id == obj_id)
                and (mechanism is None or e.mechanism == mechanism)
            )
        ]
        return before - len(self.edges)

    def edges_for_subject(self, subject: str) -> List[CapEdge]:
        return [e for e in self.edges if e.subject == subject]

    def edges_for_object(self, obj_id: str) -> List[CapEdge]:
        return [e for e in self.edges if e.obj_id == obj_id]

    def objects_by_tag(self, tag: str) -> List[CapObject]:
        return [o for o in self.objects.values() if tag in o.tags]

    def objects_overlapping_pa(self, pa: int, size: int = 4096) -> List[CapObject]:
        return [o for o in self.objects.values() if o.overlaps_pa(pa, size)]

    def holders_of_object(self, obj_id: str) -> Dict[str, Rights]:
        out: Dict[str, Rights] = {}
        for e in self.edges:
            if e.obj_id == obj_id:
                out[e.subject] = out.get(e.subject, Rights.NONE) | e.rights
        return out

    def untrusted_subjects(self) -> Set[str]:
        return {name for name, c in self.components.items() if not c.trusted}

    def trusted_subjects(self, include_supervisor: bool = False) -> Set[str]:
        return {
            name
            for name, c in self.components.items()
            if c.trusted and (include_supervisor or name != "SUPERVISOR")
        }

    def summary_counts(self) -> Tuple[int, int, int]:
        return len(self.components), len(self.objects), len(self.edges)
