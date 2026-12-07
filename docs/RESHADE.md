# ReShade

RotaSim works with [ReShade](https://reshade.me) on Windows. ReShade is a separate program
with its own licence. RotaSim does not ship it.

## Installing

1. Download ReShade from reshade.me and run its installer.
2. Point it at `openomsi.exe` in RotaSim's folder.
   - The installer puts its files next to the game, including `ReShade.ini` and a graphics library.
3. Choose the graphics API that RotaSim draws with (Settings → Graphics API):

   | RotaSim's Graphics API | Choose in ReShade's installer |
   |---|---|
   | Auto or DirectX 12 | Direct3D 10/11/12 (`dxgi.dll`) |
   | DirectX 11 (ANGLE) | Direct3D 10/11/12 (`dxgi.dll` or `d3d11.dll`) |
   | Vulkan | Vulkan |
   | OpenGL | OpenGL (`opengl32.dll`) |

4. Pick the effects you want and start the game. `Home` opens ReShade's overlay.

## What RotaSim does when ReShade is installed

Some of this depends on the Graphics API setting, and some of it is written into `ReShade.ini`.

- **Graphics API.** With Graphics API on Auto, the game starts on the API that ReShade's library is
  for: DirectX 12 for `dxgi.dll` and `d3d12.dll`, DirectX 11 through ANGLE for `d3d11.dll`, and
  OpenGL for `opengl32.dll`.
- **Frame generation** stays off. ReShade's effects would run on the real frames only, and the
  generated frames between them would flicker.
- **Depth buffer.** RotaSim draws with a reversed depth buffer: near is 1 and far is 0. On every
  start, the game adds what is missing of the following to `PreprocessorDefinitions` in the
  `[GENERAL]` section of `ReShade.ini`:

  ```ini
  RESHADE_DEPTH_INPUT_IS_REVERSED=1
  RESHADE_DEPTH_INPUT_IS_UPSIDE_DOWN=0
  RESHADE_DEPTH_INPUT_IS_LOGARITHMIC=0
  ```

  - Depth effects (depth of field, MXAO, fog) need these values to see the world the right way
    round.
  - A value you set yourself is kept.

## Tips

- **Depth effects.** ReShade's Generic Depth add-on finds the depth buffer most reliably when the
  render scale is 100 % and no upscaler (DLSS, FSR, XeSS) is on. Then the depth buffer is the
  same size as the window.
- **Interface.** As in any game, effects apply to the interface too. Use an effect's depth mask to
  keep it off the HUD.
- **Look.** For a photographic look, start from the Photorealistic quality preset and add colour
  grading, sharpening and a little depth of field.
- **Old PCs.** On an old PC or integrated graphics, every ReShade effect costs frames. Low and
  Medium with one or two light effects (LUT, sharpening) is a good compromise.
- **Removing ReShade.** Run ReShade's installer again and choose Uninstall, or delete its files
  next to `openomsi.exe`.
