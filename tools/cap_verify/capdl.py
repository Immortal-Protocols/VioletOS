"""CapDL (.cdl) exporter for the extracted VioletOS Fogona capability graph.

Emits standard seL4 CapDL text (`arch aarch64`, `objects { ... }`, `caps { ... }`)
directly from a `CapGraph` so the extracted capability topology bridges cleanly
into upstream seL4 CapDL tooling (capDL-tool / Isabelle capDL proofs).
"""
from __future__ import annotations

import re
from typing import Dict, List, Optional, Tuple

from .model import CapEdge, CapGraph, CapObject, Component, ObjectKind, Rights


def _cdl_ident(raw: str) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9_]", "_", raw)
    if not cleaned or cleaned[0].isdigit():
        cleaned = "obj_" + cleaned
    return cleaned


def _format_size(size_bytes: Optional[int]) -> str:
    if size_bytes is None or size_bytes <= 0:
        return "4k"
    if size_bytes % (1024 * 1024) == 0:
        return f"{size_bytes // (1024 * 1024)}M"
    if size_bytes % 1024 == 0:
        return f"{size_bytes // 1024}k"
    return f"{size_bytes}"


def _format_object_decl(obj: CapObject) -> str:
    ident = _cdl_ident(obj.obj_id)
    kind = obj.kind
    attrs: List[str] = []

    if kind == ObjectKind.TCB:
        return f"  {ident} = tcb"
    if kind == ObjectKind.CNODE:
        bits = obj.size_bits if obj.size_bits is not None else 5
        return f"  {ident} = cnode ({bits} bits)"
    if kind == ObjectKind.VSPACE:
        return f"  {ident} = pgd"
    if kind == ObjectKind.ENDPOINT:
        return f"  {ident} = ep"
    if kind == ObjectKind.NOTIFICATION:
        return f"  {ident} = notification"
    if kind == ObjectKind.ASID_POOL:
        return f"  {ident} = asid_pool"
    if kind == ObjectKind.IRQ_HANDLER:
        return f"  {ident} = irq"
    if kind == ObjectKind.SMC:
        return f"  {ident} = smc /* platform SMC capability */"
    if kind == ObjectKind.REPLY:
        return f"  {ident} = reply"
    if kind == ObjectKind.SCHED_CONTROL:
        return f"  {ident} = sched_control"
    if kind == ObjectKind.UNTYPED:
        if obj.size_bits is not None:
            attrs.append(f"{obj.size_bits} bits")
        if obj.paddr is not None:
            attrs.append(f"paddr: {obj.paddr:#x}")
        attr_s = f" ({', '.join(attrs)})" if attrs else ""
        return f"  {ident} = ut{attr_s}"
    # FRAME or DEVICE_MMIO
    attrs.append(_format_size(obj.size_bytes))
    if obj.paddr is not None:
        attrs.append(f"paddr: {obj.paddr:#x}")
    return f"  {ident} = frame ({', '.join(attrs)})"


def _format_cap_rights(rights: Rights, is_frame: bool = False) -> List[str]:
    out: List[str] = []
    if rights & Rights.READ:
        out.append("R")
    if rights & Rights.WRITE:
        out.append("W")
    if not is_frame:
        if rights & Rights.GRANT:
            out.append("G")
        if rights & Rights.GRANT_REPLY:
            out.append("GReply")
    return out


def export_capdl(graph: CapGraph) -> str:
    """Serialize `graph` into valid AArch64 CapDL (.cdl) text."""
    lines: List[str] = [
        "/*",
        f" * VioletOS seL4 CapDL specification — target: {graph.target}",
        " * Generated directly from C sources by tools/cap_verify/capdl.py.",
        " * Source SHA-256 provenance:",
    ]
    for path, digest in sorted(graph.source_hashes.items()):
        lines.append(f" *   {path}: {digest[:16]}")
    active_feats = [k for k, v in sorted(graph.features.items()) if v and k.startswith("FOGONA_")]
    lines.append(f" * Active Fogona features: {', '.join(active_feats) if active_feats else '(none)'}")
    lines.append(" */")
    lines.append("")
    lines.append("arch aarch64")
    lines.append("")
    lines.append("objects {")

    # Sort objects deterministically by kind then obj_id
    ordered_objs = sorted(graph.objects.values(), key=lambda o: (o.kind.value, o.paddr or 0, o.obj_id))
    for obj in ordered_objs:
        comment = f" /* {obj.name} [{obj.source}] */" if obj.name else ""
        lines.append(f"{_format_object_decl(obj)}{comment}")

    lines.append("}")
    lines.append("")
    lines.append("caps {")

    # Group edges by subject into CSpace vs VSpace vs bound notification
    cspace_caps: Dict[str, List[CapEdge]] = {}
    vspace_caps: Dict[str, List[CapEdge]] = {}
    bound_ntfns: Dict[str, List[CapEdge]] = {}

    for edge in graph.edges:
        if edge.mechanism == "page_map":
            vspace_caps.setdefault(edge.subject, []).append(edge)
        elif edge.mechanism == "bound_ntfn":
            bound_ntfns.setdefault(edge.subject, []).append(edge)
        else:
            cspace_caps.setdefault(edge.subject, []).append(edge)

    ordered_comps: List[Component] = sorted(
        graph.components.values(),
        key=lambda c: (-1 if c.proc_id is None else c.proc_id, c.name),
    )

    for comp in ordered_comps:
        cnode_ident = _cdl_ident(comp.cnode_id)
        vspace_ident = _cdl_ident(comp.vspace_id)
        tcb_ident = _cdl_ident(comp.tcb_id)

        # CNode slots
        cedges = cspace_caps.get(comp.name, [])
        if cedges:
            lines.append(f"  {cnode_ident} {{")
            auto_slot = 0x100
            seen_entries: List[Tuple[int, str]] = []
            for e in cedges:
                slot = e.slot if e.slot is not None else auto_slot
                if e.slot is None:
                    auto_slot += 1
                target = _cdl_ident(e.obj_id)
                obj = graph.objects.get(e.obj_id)
                is_frame = obj is not None and obj.kind in (ObjectKind.FRAME, ObjectKind.DEVICE_MMIO)
                attrs = _format_cap_rights(e.rights, is_frame=is_frame)
                if e.badge is not None and e.badge != 0:
                    attrs.append(f"badge: {e.badge:#x}")
                attr_s = f" ({', '.join(attrs)})" if attrs else ""
                note = f" /* {e.source} */" if e.source else ""
                seen_entries.append((slot, f"    {slot:#x}: {target}{attr_s}{note}"))
            for _, row_text in sorted(seen_entries, key=lambda x: (x[0], x[1])):
                lines.append(row_text)
            lines.append("  }")
            lines.append("")

        # VSpace mappings
        vedges = vspace_caps.get(comp.name, [])
        if vedges:
            lines.append(f"  {vspace_ident} {{")
            v_entries: List[Tuple[int, str]] = []
            for idx, e in enumerate(vedges):
                va = e.vaddr if e.vaddr is not None else (0xF0000000 + idx * 0x1000)
                target = _cdl_ident(e.obj_id)
                attrs = _format_cap_rights(e.rights, is_frame=True)
                if e.cached is True:
                    attrs.append("cached")
                elif e.cached is False:
                    attrs.append("uncached")
                if e.executable is False:
                    attrs.append("xn")
                attr_s = f" ({', '.join(attrs)})" if attrs else ""
                note = f" /* {e.source} */" if e.source else ""
                v_entries.append((va, f"    {va:#010x}: {target}{attr_s}{note}"))
            for _, row_text in sorted(v_entries, key=lambda x: (x[0], x[1])):
                lines.append(row_text)
            lines.append("  }")
            lines.append("")

        # TCB bindings
        lines.append(f"  {tcb_ident} {{")
        lines.append(f"    cspace: {cnode_ident}")
        lines.append(f"    vspace: {vspace_ident}")
        for b in bound_ntfns.get(comp.name, []):
            lines.append(f"    bound_notification: {_cdl_ident(b.obj_id)}")
        lines.append("  }")
        lines.append("")

    lines.append("}")
    lines.append("")
    return "\n".join(lines)
