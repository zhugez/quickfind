# Fynix brand guidelines

**Find anything. Instantly.**

Fynix is a native, open-source desktop search launcher for Windows. Fast, quiet, reliable. The tagline is aspirational, not a measured latency claim.

## Identity
- Product name: Fynix; wordmark: fynix.
- Symbol: forward-cut F and a diamond representing a search hit.
- Use [dark logo](../assets/brand/logo-dark.svg) on dark surfaces, [light logo](../assets/brand/logo-light.svg) on light surfaces, and [app icon](../assets/brand/icon.svg) for square placements. Monochrome variant is available.
- Keep clear space of at least 20% of symbol width. Minimum recommended icon size 24 px; inspect smaller raster sizes manually. Never stretch, rotate, add shadows or recolor arbitrarily.
- SVG wordmarks use text with a font fallback; outline text before final distribution for consistent rendering.

## Color and typography
Default Catppuccin Mocha; also support Macchiato, Frappé and Latte. See [semantic tokens](../assets/brand/tokens.json). Use Mauve for identity and selection accents, Blue for secondary actions, Teal for supporting accents. Use semantic status colors with text/icons; never color alone. Check contrast for each foreground/background pairing (especially Latte).

Geist for UI, JetBrains Mono for paths and technical details, Segoe UI as Windows fallback. Fonts are not bundled. Use 14px body, 12px metadata, 16px search input; respect DPI and OS text scaling.

## Interface
Compact keyboard-first search. Use 4px spacing grid, 8px result radius, 12px popup radius. Clear selection, visible keyboard focus, matched text, file type icon, title and secondary path. Avoid decorative gradients, excessive cards and unnecessary animation. Respect reduced motion. Keep local search private by default.

## Voice
Concise, concrete, calm. Prefer 'Search files and apps' over hype. Do not claim benchmarks or features that have not been verified.

## Integration checklist
- The window title, tray, Explorer menu, executable and Windows version metadata use Fynix. The app has no installer.
- GPUI reads the four token palettes. Existing appearance settings remain in the QuickFind settings directory.
- `fynix.ico` derives from the square SVG and includes 16, 24, 32, 48, 64, 128 and 256 px frames.
- The Windows artifact is `fynix-windows` and contains `Fynix.exe`. Internal Cargo package names and the repository name are unchanged.
- See the [release gates](NEXT.md) for remaining Windows validation.
- Check trademark and domain availability before a public launch.
