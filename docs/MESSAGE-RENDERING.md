# Message rendering and direction

Required when touching message HTML, images, direction or outgoing MIME.

## HTML and resources

- The message is drawn on a fixed light page (`#ececec`) with dark text (`#1f2328`), blue links (`#0969da`) and grey quotes (`#59636e`) in Adwaita Sans, declared once as the `canvas*Color` properties of `MessageReader.qml`; the rest of the window follows the Omarchy theme.
- Qt rich text can fetch resources, ignores `display:none`, and can draw stylesheet text. Sanitize before handing HTML to it: tokenize → tree → clean → serialize. Regex tag matching fails on quoted `>` characters. Do not turn this intentionally limited parser into an HTML5 tree builder that rearranges sender content.
- Keep `MAX_TREE_DEPTH`: recursive tree walks run on the shell's GUI thread. Sanitize once per message; derive formatted, reading and fallback plain-text views from that result. Cache sender HTML, not sanitizer output, so fixes apply to cached mail.
- Reading mode builds a fresh tree with text, checked `href`/`src`, and capped numeric image dimensions only. Do not copy sender class/style/color/alignment/background attributes.
- Escape text-node `<` and `>` when serializing: unwrapping and joining nodes can otherwise create new markup. Decode character references in style values before splitting declarations.
- HTML `background` is a resource URL, not a color. Refuse resource attributes before evaluating appearance preferences.
- Hidden-content detection must not treat container `font-size:0`, unclipped `max-height:0`, or `mso-hide:all` as universally hidden. Child font sizes, overflow and Outlook-only semantics matter.
- Reading-mode links allow `mailto:` and public-host HTTP(S). Refused addresses leave their labels visible. A clicked `mailto:` link opens a draft without its `attach` fields: only a mailto handed in by the desktop attaches files.
- Never let Qt fetch original remote image URLs. With images enabled, fetch through `scripts/image_fetch.py` and `public_http.py`: checked public DNS, pinned connections, no redirects, size/deadline bounds, and supported raster signatures matching the declared type. `public.image` writes each successful image once, by its SHA-256, to the private runtime directory `$XDG_RUNTIME_DIR/omamail/images/` (cleared when `omamail serve` starts) and answers its `file://` URL in `data`; the reader's `remoteImageData` map carries those short URLs, the renderer accepts only URLs naming a file there, and Qt's pixmap cache decodes each file once across repaints. Omit pending/refused sources. Exclude tracking pixels and hidden images.
- `public.image` shrinks oversized PNG and JPEG bodies (`src/public_http/downscale.rs`) because Qt decodes every image at full size on the GUI thread. Anything over 2400 px wide or 6 MP is resized to at most 1600 px wide and about 4 MP, keeping the aspect ratio, camera rotation and PNG transparency (not ICC profiles or APNG animation); everything else, and anything that fails to decode, is returned exactly as fetched. Decoding is one image at a time, off the async threads, and an image is refused (`public_image_refused`) when it declares more than 100 MP or its header prices the decode and resize above 512 MiB (the decoded size, plus the larger of the resize intermediate, 16 bytes a pixel of the source width by the target height, and the decoder's extra buffers, a second full-size buffer for an interlaced PNG or 2 bytes a component and pixel for a progressive JPEG, plus 64 MiB; so wide images are cheap and tall narrow ones are not, and about 42 MP of 16-bit RGBA fits only when it is not tall). The outcome for each body, including a failed decode, is cached by content hash (32 MiB, least recently used evicted first), so reopening a message does not repeat the work.
- Sanitized and reading documents share the same policy: `maxImages` bounds all rendered inline, CID and remote images, and each document admits at most 16 MiB of embedded data URI bytes. Image data does not count toward the separate 120,000-character markup/layout refusal. Refused images never reach Qt.
- "I am not seeing html mail in html mode in all cases. examples are the app email I sent to myself from my iphone. the iphone mail client can see the pasted image in the body, and the native gmail client in the browser also sees it. omamail shows no embedded image at all."
- "images embedded in an email should have a download option, not just a copy option.  both options should be available in the context menu."
- Remote images default off. “Always show” grants the standing preference; Settings revokes it. See [security boundaries](SECURITY-BOUNDARIES.md).

## Direction and MIME

- Direction belongs to content, not interface mirroring. Leave Qt's natural paragraph direction and `Text.ElideRight` behavior alone when correct; use `undefined` to restore natural horizontal alignment.
- Ask `Direction.resolveSubject`, not `resolve`, for subjects: Latin reply prefixes otherwise override Arabic/Persian text.
- Qt honors `dir`, not CSS `direction`; `promoteDirection` translates it. Base direction and physical stylesheet sides must agree (`baseDirectionAttribute`) or list markers can disappear. A sender's explicit element direction overrides the base default.
- Outgoing right-to-left plain text gains a minimal HTML alternative: escaped text, preserved line breaks, `dir` on the body, no styling. Keep the unchanged plain part first. Left-to-right mail stays plain; calendar RSVPs keep exactly plain/calendar alternatives.
- `nestedBoundary` prefixes its tag so an inner delimiter cannot begin with the outer boundary and confuse multipart splitting.
- Qt ignores `dir` on table cells and their wrapping divs; retain natural first-strong-character resolution there.
