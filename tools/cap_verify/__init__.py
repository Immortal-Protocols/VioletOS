"""seL4 capability-graph extractor, formal authority-confinement verifier,
and CapDL exporter for VioletOS on Moto G Play 2024 (fogona, 8-core AArch64).
"""
from __future__ import annotations

from .capdl import export_capdl
from .extract import FogonaConfig, extract_fogona_graph
from .model import (
    CapEdge,
    CapGraph,
    CapObject,
    Component,
    DynamicNote,
    ObjectKind,
    Rights,
)
from .verify import (
    AuthorityClosure,
    TheoremResult,
    VerificationReport,
    compute_authority_closure,
    verify_fogona,
)

__all__ = [
    "AuthorityClosure",
    "CapEdge",
    "CapGraph",
    "CapObject",
    "Component",
    "DynamicNote",
    "FogonaConfig",
    "ObjectKind",
    "Rights",
    "TheoremResult",
    "VerificationReport",
    "compute_authority_closure",
    "export_capdl",
    "extract_fogona_graph",
    "verify_fogona",
]
