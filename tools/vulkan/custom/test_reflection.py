"""Shader contract tests for author.reflect_spirv.

Every fixture has a fixed expected verdict. When spirv-cross is available
(VIOLET_SPIRV_CROSS, or the Vulkan lab beside this checkout) each binary also
goes through the checks reflect_spirv replaced, kept below unchanged, and the
new reflector must never accept what they rejected.
"""
from pathlib import Path
import concurrent.futures
import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import author

TOOLS = author.repo_paths.shader_tools_dir(author.ROOT)
CROSS = Path(os.environ.get("VIOLET_SPIRV_CROSS") or
             author.ROOT.parent / "VioletOS-vulkan-lab/.tools/bin/spirv-cross")
VULKAN = author.ROOT / "tools/vulkan"
OUT = "layout(location=0) out vec4 o;\n"
PUSH = "layout(push_constant) uniform P { vec4 a; vec4 b; vec4 c; vec4 d; } pc;\n"


def legacy(binary):
    """The spirv-cross checks from before reflect_spirv, verbatim in effect."""
    raw = binary.read_bytes()
    words = struct.unpack("<" + "I" * (len(raw) // 4), raw)
    caps = []
    at = 5
    while at < len(words):
        count, op = words[at] >> 16, words[at] & 65535
        if not count:
            raise ValueError("Invalid SPIR-V instruction length")
        if op == 17:
            caps.append(words[at + 1])
        at += count
    if set(caps) - {1}:
        raise ValueError("Unsupported SPIR-V capability: " + str(caps))
    reflection = json.loads(author.run([CROSS, binary, "--reflect"]).stdout)
    if reflection.get("entryPoints") != [{"name": "main", "mode": "frag"}]:
        raise ValueError("Expected one main fragment entry point")
    for resource in ("textures", "separate_images", "separate_samplers", "images", "ssbos", "ubos",
                     "subpass_inputs", "acceleration_structures"):
        if reflection.get(resource):
            raise ValueError("Unsupported descriptor resources: " + resource)
    if reflection.get("inputs"):
        raise ValueError("Fullscreen renderer does not provide fragment vertex inputs")
    outputs = reflection.get("outputs", [])
    if len(outputs) != 1 or outputs[0].get("type") != "vec4" or outputs[0].get("location") != 0:
        raise ValueError("Expected one vec4 output at location zero")
    pushes = reflection.get("push_constants", [])
    if len(pushes) != 1:
        raise ValueError("Expected the game push constant block")
    members = reflection["types"][pushes[0]["type"]]["members"]
    if len(members) != 4 or any(m.get("type") != "vec4" or m.get("offset") != i * 16 or m.get("array")
                                for i, m in enumerate(members)):
        raise ValueError("Game ABI requires exactly four vec4 push members at offsets 0,16,32,48")


def glsl(body="o=pc.a+pc.d;", out=OUT, push=PUSH, top="", version="450"):
    return f"#version {version}\n{top}{out}{push}void main(){{{body}}}\n"


ACCEPT = {
    "minimal": glsl(),
    "frag-coord": glsl("o=pc.a*gl_FragCoord;"),
    "front-facing": glsl("o=gl_FrontFacing?pc.a:pc.b;"),
    "frag-depth": glsl("o=pc.a;gl_FragDepth=.5;"),
    "mediump-output": glsl(out="layout(location=0) out mediump vec4 o;\n"),
    "implicit-main-only-push-read": glsl("o=vec4(pc.b.x);"),
    "spec-constant": glsl("o=pc.a*K;", top="layout(constant_id=3) const float K=2.;\n"),
    "local-arrays-and-structs": glsl("vec4 t[3]=vec4[3](pc.a,pc.b,pc.c);S s;s.v=t[int(gl_FragCoord.x)%3];o=s.v;",
                                     top="struct S{vec4 v;};\n"),
    "reordered-explicit-offsets": glsl(push="layout(push_constant) uniform P { layout(offset=0) vec4 a; "
                                       "layout(offset=16) vec4 b; layout(offset=32) vec4 c; "
                                       "layout(offset=48) vec4 d; } pc;\n"),
}
REJECT = {
    "sampler2D": glsl("o=pc.a+texture(t,vec2(.5));", top="layout(set=0,binding=0) uniform sampler2D t;\n"),
    "separate-image-sampler": glsl("o=pc.a+texture(sampler2D(t,s),vec2(.5));",
                                   top="layout(binding=0) uniform texture2D t;layout(binding=1) uniform sampler s;\n"),
    "storage-image": glsl("o=pc.a+imageLoad(t,ivec2(0));", top="layout(binding=0,rgba8) uniform image2D t;\n"),
    "ubo": glsl("o=pc.a+u.x;", top="layout(binding=0) uniform U{vec4 x;} u;\n"),
    "ssbo": glsl("o=pc.a+u.x;", top="layout(binding=0) readonly buffer U{vec4 x;} u;\n"),
    "subpass-input": glsl("o=pc.a+subpassLoad(s);",
                          top="layout(input_attachment_index=0,binding=0) uniform subpassInput s;\n"),
    "vertex-input": glsl("o=pc.a+vec4(v,1);", top="layout(location=0) in vec3 v;\n"),
    "flat-input": glsl("o=pc.a*float(v);", top="layout(location=0) flat in int v;\n"),
    "input-block": glsl("o=pc.a+i.v;", top="layout(location=0) in I{vec4 v;} i;\n"),
    "output-location-1": glsl(out="layout(location=1) out vec4 o;\n"),
    "two-outputs": glsl("o=pc.a;q=pc.b;", top="layout(location=1) out vec4 q;\n"),
    "vec3-output": glsl("o=pc.a.xyz;", out="layout(location=0) out vec3 o;\n"),
    "ivec4-output": glsl("o=ivec4(pc.a);", out="layout(location=0) out ivec4 o;\n"),
    "uvec4-output": glsl("o=uvec4(pc.a);", out="layout(location=0) out uvec4 o;\n"),
    "no-output": glsl("gl_FragDepth=pc.a.x;", out=""),
    "no-push": glsl("o=vec4(1);", push=""),
    "three-members": glsl("o=pc.a;", push="layout(push_constant) uniform P { vec4 a; vec4 b; vec4 c; } pc;\n"),
    "five-members": glsl(push="layout(push_constant) uniform P { vec4 a; vec4 b; vec4 c; vec4 d; vec4 e; } pc;\n"),
    "vec3-member": glsl("o=pc.a;", push="layout(push_constant) uniform P { vec4 a; vec4 b; vec4 c; vec3 d; } pc;\n"),
    "ivec4-member": glsl("o=pc.a+vec4(pc.d);",
                         push="layout(push_constant) uniform P { vec4 a; vec4 b; vec4 c; ivec4 d; } pc;\n"),
    "matrix-member": glsl("o=pc.m[0];", push="layout(push_constant) uniform P { mat4 m; } pc;\n"),
    "array-block": glsl("o=pc.a[0];", push="layout(push_constant) uniform P { vec4 a[4]; } pc;\n"),
    "array-member": glsl("o=pc.a+pc.d[0];",
                         push="layout(push_constant) uniform P { vec4 a; vec4 b; vec4 c; vec4 d[1]; } pc;\n"),
    "shifted-offsets": glsl(push="layout(push_constant) uniform P { layout(offset=16) vec4 a; vec4 b; vec4 c; vec4 d; } pc;\n"),
    "swapped-offsets": glsl(push="layout(push_constant) uniform P { layout(offset=16) vec4 a; layout(offset=0) vec4 b; "
                                 "layout(offset=32) vec4 c; layout(offset=48) vec4 d; } pc;\n"),
    "float64": glsl("o=pc.a*float(double(pc.b.x)*2.0lf);"),
    "sample-rate": glsl("o=pc.a*float(gl_SampleID);"),
    "derivative-control": glsl("o=dFdxFine(pc.a*gl_FragCoord);"),
    "syntax": "#version 450\nnot a shader",
    "include": '#version 450\n#include "x"\nvoid main(){}',
}

# The old checks accepted these although the contract says one vec4 output.
TIGHTENED = {
    "vec4-array-output-1": glsl("o[0]=pc.a;", out="layout(location=0) out vec4 o[1];\n"),
    "vec4-array-output-2": glsl("o[0]=pc.a;o[1]=pc.b;", out="layout(location=0) out vec4 o[2];\n"),
}
for value in ("1./0.", "-1./0.", "0./0."):
    REJECT["nonfinite-spec-constant " + value.replace("/", "over")] = glsl(
        "o=pc.a*K;", top=f"layout(constant_id=0) const float K={value};\n")

ASM = """OpCapability Shader
OpMemoryModel Logical GLSL450
OpEntryPoint {model} %main "{name}" {interface}
{mode}
OpDecorate %o Location 0
OpDecorate %P Block
OpMemberDecorate %P 0 Offset 0
OpMemberDecorate %P 1 Offset 16
OpMemberDecorate %P 2 Offset 32
OpMemberDecorate %P 3 Offset 48
%void = OpTypeVoid
%fn = OpTypeFunction %void
%float = OpTypeFloat 32
%v4 = OpTypeVector %float 4
%P = OpTypeStruct %v4 %v4 %v4 %v4
%pp = OpTypePointer PushConstant %P
%po = OpTypePointer Output %v4
%pc = OpVariable %pp PushConstant
%o = OpVariable %po Output
%zero = OpConstantNull %v4
%main = OpFunction %void None %fn
%l = OpLabel
OpStore %o %zero
OpReturn
OpFunctionEnd
"""


def asm(name="main", interface="%pc %o", model="Fragment", mode="OpExecutionMode %main OriginUpperLeft"):
    return ASM.format(name=name, interface=interface, model=model, mode=mode)


@unittest.skipUnless((TOOLS / "glslc").is_file() and (TOOLS / "spirv-val").is_file(),
                     "needs glslc and spirv-val")
class Contract(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.dir = Path(cls.temp.name)

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def verdict(self, name, source):
        """Return (binary or None, rejection reason or None) from validate()."""
        out = self.dir / name
        try:
            author.validate(source, out)
        except ValueError as exc:
            binary = out / "custom.spv"
            return (binary if binary.is_file() else None), str(exc)
        return out / "custom.spv", None

    def assemble(self, name, text):
        source, binary = self.dir / (name + ".spvasm"), self.dir / (name + ".spv")
        source.write_text(text)
        author.run([TOOLS / "spirv-as", "--target-env", "vulkan1.3", source, "-o", binary])
        author.run([TOOLS / "spirv-val", "--target-env", "vulkan1.3", binary])
        return binary

    def check(self, cases, accepted):
        with concurrent.futures.ThreadPoolExecutor(8) as pool:
            results = dict(zip(cases, pool.map(lambda kv: self.verdict(*kv), cases.items())))
        for name, (binary, reason) in results.items():
            with self.subTest(case=name):
                self.assertEqual(reason is None, accepted, reason)
                if binary is not None and CROSS.is_file():
                    if accepted:
                        legacy(binary)
                    else:
                        with self.assertRaises(ValueError):
                            legacy(binary)

    def sources(self, cases):
        paths = {}
        for name, text in cases.items():
            paths[name] = self.dir / (name + ".frag")
            paths[name].write_text(text)
        return paths

    def test_shipped_shaders(self):
        shipped = sorted((VULKAN / "app-shader/examples").glob("*/scene.frag"))
        shipped += [VULKAN / "play/scene.frag", VULKAN / "sunset/scene.frag"]
        self.assertGreaterEqual(len(shipped), 8)
        self.check({p.parent.name: p for p in shipped}, True)

    def test_accepted(self):
        self.check(self.sources(ACCEPT), True)

    def test_rejected(self):
        self.check(self.sources(REJECT), False)

    def test_array_outputs_are_rejected(self):
        for name, path in self.sources(TIGHTENED).items():
            with self.subTest(case=name):
                self.assertEqual(self.verdict(name, path)[1], "Expected one vec4 output at location zero")

    @unittest.skipUnless((TOOLS / "spirv-as").is_file(), "needs spirv-as")
    def test_assembled_modules(self):
        good = self.assemble("asm-good", asm())
        author.reflect_spirv(good.read_bytes())
        bad = {"unlisted-push": asm(interface="%o"), "other-entry": asm(name="mainly"),
               "vertex": asm(model="Vertex", mode=""),
               "grouped-offset": asm().replace(
                   "%void =", "OpDecorate %g Offset 64\n%g = OpDecorationGroup\n"
                   "OpGroupMemberDecorate %g %P 3\n%void =", 1)}
        for name, text in bad.items():
            with self.subTest(case=name):
                binary = self.assemble("asm-" + name, text)
                with self.assertRaises(ValueError):
                    author.reflect_spirv(binary.read_bytes())
                if CROSS.is_file():
                    with self.assertRaises(ValueError):
                        legacy(binary)
        raw = good.read_bytes()
        repeat = struct.pack("<4I", 4 << 16 | 71, 0, 30, 1)
        at = raw.index(struct.pack("<I", 4 << 16 | 71))
        repeat = repeat[:4] + raw[at + 4:at + 8] + repeat[8:]
        with self.assertRaisesRegex(ValueError, "Conflicting"):
            author.reflect_spirv(raw + repeat)
        if CROSS.is_file():
            legacy(good)

    def test_damaged_binaries_raise_only_value_error(self):
        binary, _ = self.verdict("damage", VULKAN / "play/scene.frag")
        raw = binary.read_bytes()
        damaged = [raw[:n] for n in range(0, len(raw), 4)] + [raw[:n] for n in range(24)]
        for op in (*author.SPV_MIN, 1, 400):
            for count in range(6):
                tail = struct.pack("<I", count << 16 | op) + b"\1\0\0\0" * max(count - 1, 0)
                damaged.append(raw + tail)
        for data in damaged:
            try:
                author.reflect_spirv(data)
            except ValueError:
                pass
        for op, shortest in author.SPV_MIN.items():
            for count in range(1, shortest):
                with self.subTest(op=op, count=count), self.assertRaises(ValueError):
                    author.reflect_spirv(raw + struct.pack("<I", count << 16 | op) + bytes(4 * count - 4))


if __name__ == "__main__":
    print("previous spirv-cross checks:", CROSS if CROSS.is_file() else "NOT RUN, set VIOLET_SPIRV_CROSS")
    unittest.main()
