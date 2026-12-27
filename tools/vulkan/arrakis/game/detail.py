"""Optional matched-scene quality profile for the pinned Arrakis phone port.
Changes apply only in the copied, digest-checked tree. Keep simulation intact.
"""
CHANGES = {
    "worm.h": [
        ("quality?36:24", "quality?72:36"),
        ("quality?38:24", "quality?173:107"),
        ("quality?80:36", "quality?220:74"),
        ("cover?28:(eye==2?24:18)", "cover?28:(eye==2?38:36)"),
        ("cover?24:22", "cover?24:34"),
    ],
    "model.h": [
        # Avoid work on occluded running gear across the vehicle body.
        ("if(close){\n    block(a,x+m*.428f",
         "if(close && m*dot(a.x,sub(cam,a.p))>0){\n    block(a,x+m*.428f"),
        ("gpu_active?95.f:5.6f","gpu_active?32.f:5.6f"),
        ("gpu_active?60:12","gpu_active?25:12"),
        ("gpu_active?90:28","gpu_active?38:28"),
    ],
    "fittings.h": [
        ("gpu_active?85:9","gpu_active?30:9"),
    ],
    "sequence.h": [
        # Replace the four individual strokes per face with the chitin
        # shader. This frees the alpha stream for dust and loose debris.
        ("if(fine)loop(m,4)", "if(fine&&!gpu_active)loop(m,4)"),
    ],
    "engine.c": [
        ("gpu_emit_opaque_quad(a,b,c,d,col);",
         "gpu_emit_opaque_quad(a,b,c,d,col,material==HIDE);"),
    ],
    "gpu_render.h": [
        # This is CPU staging only. The compact signed descriptors remain
        # unchanged, independently bounded by the per-stream draw limits.
        ("GPU_MAX_VB_VERTS = 32768,", "GPU_MAX_VB_VERTS = 49152,"),
        ("t_now + 0.25f", "t_now + 1.f/15.f"),
        ("gpu_emit_opaque_quad(V a, V b, V c, V d, U col)",
         "gpu_emit_opaque_quad(V a, V b, V c, V d, U col, int chitin)"),
        # Opaque alpha is otherwise 1, no extra VBO bandwidth needed.
        ("if (gpu_in_bounds(v0) && gpu_in_bounds(v1) && gpu_in_bounds(v2) && gpu_in_bounds(v3) &&\n        gpu_opaque_qn",
         "if (chitin) v0.color[3]=v1.color[3]=v2.color[3]=v3.color[3]=0;\n    "
         "if (gpu_in_bounds(v0) && gpu_in_bounds(v1) && gpu_in_bounds(v2) && gpu_in_bounds(v3) &&\n        gpu_opaque_qn"),
    ],
}

def apply(name, text):
    for old, new in CHANGES.get(name, []):
        if text.count(old) != 1:
            raise ValueError(f"Arrakis detail profile incompatible with {name}: {old}")
        text = text.replace(old, new)
    return text
