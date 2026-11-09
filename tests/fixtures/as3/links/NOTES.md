# links

`navigateToURL` inline, through a typed local `URLRequest`, and with a
window given literally or in a variable. Our own code and URLs
(`example.org`), written for this fixture.

## Document

One scene, 1 frame, ActionScript 3 (strict). `siteBtn` (10,10), `helpBtn`
(105,10), `mailBtn` (200,10).

| listener | AS3 | AS2 written by the translator |
|---|---|---|
| `openSite` | `navigateToURL(new URLRequest("https://example.org/site"))` | `getURL("https://example.org/site", "_blank")` |
| `openHelp` | `var request:URLRequest = new URLRequest("help/index.html"); navigateToURL(request, "_self")` | `var request = {url: "help/index.html"}; getURL(request.url, "_self")` |
| `openMail` | `var where:String = "_top"; navigateToURL(new URLRequest("mailto:team@example.org"), where)` | `var where = "_top"; getURL("mailto:team@example.org", where)` |

## Clicks (`input.txt`) and run

3 clicks, 5 frames. A link opens nothing in a headless run and leaves no
line in the log, so each listener traces after its link.

## Expected trace and the AS3 rule behind each line

| # | line | rule |
|---|---|---|
| 1 | `links ready` | Frame 1's script. |
| 2 | `site requested` | `navigateToURL` returns; the statement after it runs. Without a window AS3 opens a new one (`_blank`), unlike AS2's `getURL`, which uses the current one. |
| 3 | `help requested: help/index.html` | A `URLRequest`'s `url` reads back the string it was made with. |
| 4 | `mail requested in _top` | The window argument is any string expression. |

## Checks

- `as3_golden.rs` runs the trace and, in `links_open_their_windows`, reads
  the disassembly of our SWF (`jazari-cli dump --swf`): `GetUrl
  "https://example.org/site", "_blank"` in `openSite`; `request.url`
  (`GetMember`), then `Push "_self"` and `GetUrl2` in `openHelp`; and in
  `openMail` the URL pushed with the register holding `"_top"`, then
  `GetUrl2`.
- AS3 twin (Ruffle's AVM2): the same 4 lines and the same root frames as the
  translation. Neither run shows where a link would open; the disassembly
  check covers that.
