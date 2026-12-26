# BROWSEMEgg

**BROWSEMEgg is a lightweight browser experiment written in Rust.** This first milestone establishes a native Windows desktop shell, a small text-first browsing pipeline, and a streaming download manager.

## What works in this milestone

- Native desktop window with an address/search bar.
- HTTP and HTTPS requests handled off the UI thread.
- Reused HTTP client connections and gzip/Brotli response decompression.
- HTML parsing for headings, paragraphs, lists, code, quotes, and links.
- Back, forward, and reload navigation.
- Persistent bookmarks with open/remove controls and Ctrl+D / Ctrl+Shift+B shortcuts.
- Streaming file downloads that write chunks directly to disk instead of buffering the whole file in RAM.
- Up to three simultaneous downloads.
- Download progress and output under the user's Downloads/BROWSEMEgg folder.
- A 2 MiB page-response limit and bounded extracted text/link counts to reduce memory use.
- Windows x64 release builds through GitHub Actions.

## Important limitation

This is **not yet a full modern browser engine**. It does not execute JavaScript, implement the CSS layout/painting model, or display images, video, web fonts, or complex interactive applications. The first milestone intentionally uses a text-first reader approach to keep the implementation small and predictable. Many modern websites will therefore look incomplete or won't work.

A from-scratch browser engine needs separate HTML parsing, CSS style/layout, painting/compositing, JavaScript, storage/cookies, accessibility, and web-platform compatibility work. Those are future milestones, not features this starter claims to have.

## Build on Windows

Install the current stable Rust toolchain, then run:

    cargo run

Build an optimized executable:

    cargo build --release

The executable is created at target/release/browsem-egg.exe.

Downloads are saved in the user's Downloads/BROWSEMEgg folder.

## Performance approach

The first version avoids keeping full media resources, JavaScript heaps, or multiple rendered tabs in memory. Network tasks run in a small two-worker Tokio runtime. Page responses are capped at 2 MiB, extracted content is bounded, HTTP connections are reused, and file downloads are streamed to disk.

These choices are intended to reduce overhead; actual RAM use and browsing speed still depend on the page, network, and machine. Rust alone does not guarantee a faster browser.

## Roadmap

1. **Foundation:** desktop shell, HTTP fetch, text extraction, history, streamed downloads.
2. **Browser basics (current):** persistent bookmarks, open/remove controls, keyboard shortcuts.
3. **Rendering engine:** CSS parsing, style calculation, block/inline layout, scrolling, painting.
4. **Web compatibility:** JavaScript runtime integration, forms, cookies, local storage, and standards tests.
5. **Optimization:** profiling, caching, image decoding controls, process/resource budgets, and low-memory testing.

## License

MIT. See LICENSE.
