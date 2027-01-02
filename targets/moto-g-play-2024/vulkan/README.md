# Moto G Play 2024 Vulkan game fixtures

The phone image embeds these reviewed Turnip command buffers. A normal build reads them directly from this directory. They are separate from the GPU firmware extracted from the factory image.

| File | Game | Recorder output under `build/` |
| --- | --- | --- |
| [neon.fixed](neon.fixed) | Neon Run | [vulkan-template/neon.fixed](../../../tools/vulkan/template/README.md) |
| [prism.fixed](prism.fixed) | Prism Bounce | [vulkan-multi/prism-bounce/game.fixed](../../../tools/vulkan/multi/README.md) |
| [moon.fixed](moon.fixed) | Moon Lander | [vulkan-multi/moon-lander-vk/game.fixed](../../../tools/vulkan/multi/README.md) |
| [sunset.fixed](sunset.fixed) | Sunset Prism | [vulkan-sunset/sunset-prism/game.fixed](../../../tools/vulkan/sunset/README.md) |

For an intentional update, follow the linked recorder instructions, verify the generated output, and review the change before replacing a fixture. Update its SHA-256 in [the board builder](../build.py) in the same commit. Run `python3 tools/test_phone_image.py FogonaBootV4Tests` from the repository root.
