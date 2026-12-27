This local workflow lets an author edit an existing game's fragment shader, validate compatibility and see an actual Mac Vulkan result before considering a new trusted phone preset.

Run python3 tools/vulkan/custom/demo.py to reproduce the example. It derives Prism Bounce's original shader from the shipped sunset preset, writes both to build/vulkan-custom, renders identical inputs through both shaders, compares three visible frames and creates build/vulkan-custom/index.html. The before and after previews use the same original game model.

For your own edit, copy an example's scene.frag to a local draft, edit it, then run

    python3 tools/vulkan/custom/author.py validate /absolute/path/draft.frag --out build/vulkan-custom/my-check
    python3 tools/vulkan/custom/author.py preview /absolute/path/draft.frag --game prism-bounce --out build/vulkan-custom/my-preview

Supported existing models are neon-run, prism-bounce, moon-lander-vk and each example under tools/vulkan/app-shader/examples. Everything needed ships in this checkout except MoltenVK: set VIOLET_MOLTENVK_DIR, or VIOLET_VULKAN_LIBRARY for a library with its include folder nearby. The preview compiler builds a host renderer from tools/vulkan/play/main.c, host.c in this folder and the selected C game model. It executes 48 identical input steps, then saves frames 1, 20 and 48 as lossless PNG and raw RGBA. Source drafts remain separate from original game files.

Validation compiles GLSL to SPIR-V for Vulkan 1.3, runs spirv-val, inspects capabilities and reflects the compiled interface. It accepts a single main fragment entry, one vec4 output at location zero, and the same four-vec4 push block at offsets 0,16,32,48. This renderer does not bind descriptors or provide interpolated vertex inputs. Descriptor resources, mismatched push layouts, extra capabilities, unsupported outputs and vertex inputs are rejected. Sources above 128 KiB are rejected before compilation.

Reflection is plain Python in author.py. Run python3 tools/vulkan/custom/test_reflection.py to test it. With VIOLET_SPIRV_CROSS set to a spirv-cross binary, the test also checks that nothing is accepted that the earlier spirv-cross checks rejected.

The demonstration passed three visible comparisons. At frame 20, 73,659 of 73,728 pixels changed by more than 12 color levels in at least one channel, while score stayed unchanged. The shader modifies only the palette. Rejection tests covered a sampled texture descriptor, an incompatible push member, an output at location one, an unavailable vertex input, invalid syntax and oversized source. Individual reasons and hashes are preserved in results.json. The image was visually checked.

These checks establish compatibility with the local fullscreen renderer. They do not prove shader termination or implement a security sandbox. The preview accepts local author input and has bounded subprocess waits. It is not exposed as an untrusted remote service. No shader or raw GPU command is installed on a phone. The trusted phone driver continues to require separately reviewed and captured fixed presets. Shader compilation, host preview and driver acceptance remain distinct stages.
