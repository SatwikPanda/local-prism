# `src/render/` — Off-Thread PDF Rasterization & Progressive Blur

Renders compiled `LatexDoc` pages into 2x supersampled HiDPI BGRA/RGBA textures off the UI thread, extracts selectable text line geometry, and generates progressive Gaussian blur strips for floating preview overlays.

## Files

- **`mod.rs`**: Exports `blur` and `pdf_raster`.
- **`pdf_raster.rs`**: HiDPI page rasterizer & snapshot cache:
  - Constants & keys: `RENDER_SUPERSAMPLE` (2x), `PREWARM_ZOOM_PERCENTS`, `PreviewZoomKey`, `quantize_paper_width`.
  - Snapshot & cache: `RenderedDocumentSnapshot`, `RenderedPageAsset`, `PreviewRenderCache` (multi-zoom cache with closest-fallback lookup and GPU texture pending-drop queue).
  - Text geometry & selection: `RenderedTextLine`, `ExtractedSelection` supporting click-drag, word, and line hit-testing on rendered pages.
  - Off-thread API: `render_document_snapshot`, `render_document_snapshot_incremental` (reuses unchanged pages and defers pyramids), `upgrade_snapshot_pyramids`.
  - Platform backend: `mod win32_raster` uses Win32 GDI (`CreateCompatibleDC`, `CreateDIBSection`, `ExtTextOutW`) for crisp subpixel-aligned text and metrics.
- **`blur.rs`**: Fast box-approximated Gaussian blur and multi-level pyramids:
  - Types: `ProgressiveBlurConfig`, `PageBaseBitmap`, `GaussianPyramid`, `PagePlacement`, `PreviewBlurCache`.
  - Operations: `boxes_for_gauss`, `fast_gaussian_blur_bgra`, `downsample_page_base_bgra`, `build_page_gaussian_pyramid_from_base`, `build_page_gaussian_pyramid`, `composite_progressive_blur_strip`, `composite_progressive_blur_strip_from_bases`, `apply_progressive_gaussian_blur`.

## Invariants & Gotchas

- **GPUI Texture Lifecycle**: Never drop `Arc<RenderImage>` textures synchronously without queuing/removing through `PreviewRenderCache`'s pending drop mechanism (`window.drop_image`) or GPUI GPU texture leaks/panics can occur.
- **Coordinate Space**: `RenderedTextLine` bounds are stored in logical page points while bitmaps are `RENDER_SUPERSAMPLE`× scaled; keep hit-testing and `RenderedPageAsset` scale conversions consistent.

## Maintenance Rule

Update this `AGENTS.md` (and `src/AGENTS.md` if modules change) whenever files or rendering invariants change in `src/render/`.
