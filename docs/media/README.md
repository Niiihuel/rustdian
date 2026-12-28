# A night in Atlas austral

[Watch or download the MP4](rustdian.mp4) · [Open the sample vault](../../examples/Atlas%20austral)

The recording follows one field note through Rustdian's Spanish interface. It runs for 42 seconds, with no audio. The [inline preview](tour.webp) is a shorter, accelerated excerpt.

| Time | What happens |
| --- | --- |
| 0:00 | Open *Cielo de invierno* and follow the link to *Omega Centauri*. |
| 0:03 | Search the vault for `binoculares` with **Ctrl Shift F**. Open the match in *Joyero*. |
| 0:08 | Switch to editing, type `Comparar con [[Ome`, accept the suggestion and save. |
| 0:17 | Press **Ctrl G**, zoom out and hover over *Cielo de invierno* to highlight the connected notes. |
| 0:22 | Open *Plan de observación* and move the *Dibujar* card. |
| 0:28 | Check *Dibujado* for *Omega Centauri* in *Catálogo*. Switch from the table to *Fichas*. |
| 0:36 | Use **Ctrl O** to return to the field note. |

## Capture method

The PNGs and video show Rustdian operating on disposable copies of the included vault. Each session used separate configuration, cache and data directories. No desktop, personal notes or system audio were recorded.

The project's [X11 comparison tools](../../tools/parity) use Xvfb. In the recording environment Xvfb could not open its display socket. A local capture build instead sent GPUI 0.2.2's frames to an offscreen Vulkan target using Mesa llvmpipe, with the same 1360 × 860 window size. The recording driver dispatched key and pointer events to the app. It read the graph's node positions to follow a moving node. The temporary window backend and driver are separate from the desktop build.

The video uses the resulting frames in order. Editing compresses pauses and pointer travel, draws the pointer and click highlights from the input log, and labels three keyboard shortcuts. FFmpeg encoded the output as H.264 at 30 fps. These timings are for a walkthrough and cannot measure responsiveness.

## Record a short tour locally

The [Linux recorder](../../tools/parity/record.rs) opens a fresh Xvfb display, copies the sample to a private temporary folder and drives the standard app through its local control socket. It records the note, search, graph, canvas and catalog in a shorter sequence without the editing overlays. FFmpeg only receives the display number from the Xvfb process the recorder started. If that process cannot start, recording stops.

Install Xvfb, FFmpeg with X11 capture and libx264, and a Vulkan software driver such as lavapipe. If the loader does not find lavapipe, set `VK_DRIVER_FILES` to the path of its ICD JSON file. Run the following in the repository root with Cargo's default target directory.

```sh
cargo build --locked -p rustdian-app
rustc --edition 2024 -O tools/parity/record.rs -o target/record
target/record
```

The output is `target/atlas-austral.mp4`. A second run leaves an existing recording untouched. The vault copy and temporary profile are removed when the recorder exits normally.

## Illustration

The embedded panorama [Las sierras.png](../../examples/Atlas%20austral/Im%C3%A1genes/Las%20sierras.png) illustrates a fictional observing trip. It was generated with the built-in OpenAI image tool. The app rendered it as an attachment in the note and on the canvas.

<details>
<summary>Illustration prompt</summary>

Use case: illustration-story. Create one ultra-wide landscape banner, aspect ratio about 3:1, for an astronomy field journal. A night at the Sierras de Córdoba, Argentina. A small ivory observatory with an open dome, its single window glowing warm amber, on a low rocky ridge at the right third of the panorama. A tiny winding footpath leads to it. Layered low mountain silhouettes, tufts of dry grass, distant orange lights in the valley. Across an expansive deep indigo sky, a diagonal Milky Way of intricate fine stardust in blue-violet and luminous turquoise with a few sharply drawn bright stars. A thin apricot glow near the horizon. Exquisite contemporary gouache travel illustration, confident simple shapes, graphic silhouettes, subtle screen-print grain and striking light, richly colored yet calm, no gradients of flat black. Keep the horizon and the observatory in the middle horizontal band. Full bleed to all edges. No text, no typography, no labels, no people, no logos, no borders, no UI, no watermarks.

</details>
