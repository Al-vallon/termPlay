# Interactive controls

termPlay's terminal interface is keyboard-driven. In addition to the Vim-style and arrow-key controls, you can now move between the source, library, and queue panels without reaching for the arrow keys:

| Key | Action |
| --- | --- |
| `Tab` | Focus the next panel |
| `Shift+Tab` (or `BackTab`) | Focus the previous panel |
| `h` / `←` | Focus the previous panel |
| `l` / `→` | Focus the next panel |
| `j` / `↓` | Move down in the library or queue |
| `k` / `↑` | Move up in the library or queue |
| `Enter` | Play the selected entry |

Panel focus cycles through source → library → queue. `Tab` and `Shift+Tab` are available in normal mode; search and help keep their own key handling. Use `?` to open the in-app help overlay for the complete controls list.
