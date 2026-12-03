# termPlay — Plan architecture & roadmap

> Document de plan. **Aucune fonctionnalité supplémentaire n'est implémentée par
> cette documentation.** Sources : brief produit + audit réel de l'environnement
> + résultats exécutés (Milestone 1). **Faits / hypothèses / recommandations**
> sont explicitement distingués. Voir aussi
> [`docs/adr/0001-modular-monolith.md`](adr/0001-modular-monolith.md).

**Livrables dans l'ordre demandé :**
1. [Audit de l'existant](#1-audit-de-lexistant)
2. [Comparatif architectural](#2-comparatif-architectural)
3. [Diagrammes](#3-diagrammes)
4. [Proposition d'organisation des modules](#4-proposition-dorganisation-des-modules)
5. [Roadmap avec milestones et critères d'acceptation](#5-roadmap-avec-milestones-et-critères-dacceptation)

**Statut actuel :** Milestone 1 **implémentée + vérifiée** ; commit local
`b0d377a` ; `cargo fmt` + `cargo check` + `cargo clippy` + **38 tests** verts ;
runtime pty vérifié. **Non poussé** sur GitHub. **Pas de M2 sans « go M2 ».**

---

## 1. Audit de l'existant

### 1.1 Faits vérifiés `[Fact]`

| Domaine | Constat |
|---|---|
| Répertoire projet | `/home/alex/Documents/Code/termPlay` (`~/Documents/Code/termPlay`). |
| Dépôt git | Oui ; `main` ; `origin` → `git@github.com:Al-vallon/termPlay.git` (SSH, **aucun jeton dans l'URL**). |
| Historique | Avant M1 : vide, aucun commit, remote vide (`git ls-remote` sans sortie). **Après M1 : commit `b0d377a`, 27 fichiers, `Cargo.lock` committé.** |
| Toolchain | `rustc 1.93.1`, `cargo 1.93.1`. Édition **2024** `[Recommandation]`. |
| Plateforme | **Fedora Linux 44 Workstation**. Cible **Linux** ; **core portable**. |
| Réseau crates.io | **Vérifié** : `cargo check` a téléchargé + verrouillé **70** paquets. `crossterm 0.28.1`, `ratatui 0.29.0`. |
| `mpv` | **Absent** au départ `[Fact]` ; non requis M1 ; à installer M2. |
| `yt-dlp` | **Absent** `[Fact]` ; non requis M1 ; à installer M5. |
| `ffmpeg` | **Présent** `8.1.3` ; non requis M1. |
| `script` (pty) | **Absent** ; runtime testé via **Python `pty`**. |
| Terminal (session) | `TERM=xterm-256color`, `COLORTERM=truecolor`, `NO_COLOR`/`COLORFGBG`/`TERM_PROGRAM` non définis. **Fallbacks requis.** |
| Avant M1 | Aucun `Cargo.toml`, `src`, README, docs, CI, tests, config. **Rien à réécrire.** |
| Après M1 | Structure §4 ; `docs/adr/0001-*` ; `docs/PLAN.md` ; README ; `.gitignore` `/target`. |

### 1.2 Contraintes `[Constraint]`

Voir brief : audio-only · minimal bandwidth · pas d'images/vidéo · anonymous
where supported · pas d'abonnement payant obligatoire · clavier-first ·
extensible · Ratatui + Crossterm · mpv + mpv JSON IPC · yt-dlp isolé · Serde +
TOML · **Core-first** · **état explicite** · **séparation user input / app
events / playback events / transitions / rendering** · event loop responsive ·
**pas d'état partagé mutable inutile** · **adaptateur player isolé** · **core
n'utilise pas mpv** · Track/QueueEntry/Playlist/Source/PlaybackResource ·
métadonnées communes ≠ provider · sous-processus sûrs · **pas de shell** ·
**M1 simulée + étiquetée** · **pas de M1 sans approbation explicite**.

### 1.3 Hypothèses `[Assumption]`

Paquets Fedora exacts (`dnf repoquery`) · per-app capture PipeWire + sortie
simultanée (M7) · tap PCM mpv (M7) · comportement mpv versions (M2) · droits
push SSH GitHub · **comportement interactif humain** (runtime testé en pty
automatisé, **pas** session humaine séparée).

### 1.4 Recommandation `[Recommendation]`

Projet **`termPlay`** dans `~/Documents/Code/termPlay`. **Ne pas** réutiliser un
`hello`. **Nouveau code dans ce repo.** `git` déjà init + origin. **Ne pas
pousser** sans demande. Cf. §2.

### 1.5 Dépendances système (Fedora) `[Recommendation]`

- **M1 :** Rust toolchain + terminal UTF-8. Rien d'autre. Pure Rust ratatui/crossterm.
- **M2 :** `dnf install mpv`. **Pas** `mpv-devel` (IPC JSON socket, pas `libmpv`).
- **M5 :** `dnf install yt-dlp ffmpeg python3` (ou `pipx install yt-dlp`).
- **M7 :** `pipewire pipewire-utils libpipewire-0.3` ; `fftw`/`cava` si CAVA ; `alsa-lib pulseaudio-libs`.
- audio-only/bandwidth via `--no-video --audio-display=no ytdl-format=bestaudio` (mpv) + `yt-dlp -f bestaudio` (M5).

---

## 2. Comparatif architectural

### 2.1 Options

- **A — Monolithe modulaire, crate unique.**
- **B — Cargo workspace** (`core`, `tui`, `player-mpv`, `sources`, `visualizer`, …).
- **C — Hybride / extraire `core` plus tard.**

### 2.2 Comparaison

| Critère | **A crate unique** | **B workspace** |
|---|---|---|
| Complexité | La plus basse | Plus haute |
| Dépendances | Une liste | Par crate ; `ratatui` que dans `tui` |
| Frontières | Convention + `pub(crate)` | **Dure** au compilateur |
| Tests | `cargo test` ; core headless | `--workspace` ; plus de plumbing |
| Maintenabilité | Faible churn ; risque d'érosion → discipline | Forte encapsulation |
| Extensibilité | **Traits, pas crates** | Packaging plugin-style ; surdimensionné |
| Compile | Froid rapide | Parallèle ; surcoût |
| Refactor | Bon marché | Mécanique |
| M1 | **✅** | Sur-ingénierie |

### 2.3 Recommandation `[Recommendation]`

**A — crate unique** + **`core` pur** + **`Player` trait** + types d'événements
explicites + `update` pur. **Flèches de dépendance vers l'intérieur.** **Pas de
plugin framework. Pas d'abstraction prématurée.** **Pas d'async M1.** 
**`Source`** et **`SpectrumSource`** traits **seulement** quand une 2e impl
concrète existe. 

### 2.4 ADR-0001 (résumé ; complet dans `docs/adr/0001-modular-monolith.md`)

- **Status:** Accepted. **Decision:** crate unique ; core pur ; `Player` ; pas
  workspace ; pas async M1 ; `#![forbid(unsafe_code)]` ; `Cargo.lock`.
- **Considéré :** A choisi ; B différé ; C. **Conséquences + atténuations.**
- **Migration :** si 2e binaire ou réutilisation externe `core` → workspace +
  `crates/core`. Mécanique. **Pas avant.**

### 2.5 ADR futurs (listés, non écrits)

0002 events/single-owner · 0003 `Player`+mpv IPC · 0004 async · 0005 `Source` ·
0006 `SpectrumSource` · 0007 TOML · 0008 persistence.

---

## 3. Diagrammes

### 3.1 Dépendances de modules (crate unique ; flèches entrantes)

```mermaid
graph TD
    subgraph app["app::event_loop"]
      LOOP["run loop (single owner AppState)"]
    end
    subgraph edges["adapters / I/O"]
      INPUT["input crossterm→InputEvent→Command"]
      UI["ui render(AppState)→ratatui"]
      PLAYER["player Player; SimulatedPlayer|MpvPlayer; (thread later)"]
      VIZ["visualization SpectrumFrame"]
      CONFIG["config TOML+serde"]
      SOURCES["sources later yt-dlp isolated"]
    end
    subgraph core["core (pure; no ratatui/crossterm/mpv/I/O/async)"]
      STATE["AppState + update"]
      EVENTS["InputEvent·Command·AppEvent·PlayerCommand·PlayerEvent"]
      MODEL["Track·QueueEntry·Playlist·Source·PlaybackResource"]
      TRAITS["trait Player · (Source) · (SpectrumSource)"]
    end
    LOOP --> INPUT & UI & PLAYER & VIZ & CONFIG & SOURCES
    INPUT & UI & PLAYER & VIZ & CONFIG & SOURCES --> core
    app --> core
```

### 3.2 Flux d'événements

```mermaid
sequenceDiagram
    participant U as User
    participant C as crossterm
    participant I as input
    participant L as event_loop
    participant S as AppState
    participant P as Player
    participant V as Spectrum
    participant R as render
    U->>C: key / resize
    C->>I: Event
    I->>I: InputEvent → Command
    I->>L: Command
    L->>S: AppEvent::Input
    S->>S: update → transitions + effects
    S-->>L: Vec<PlayerCommand>
    L->>P: apply PlayerCommand
    P-->>L: PlayerEvent
    L->>S: AppEvent::Playback
    S->>S: update
    loop ~16ms render tick
        L->>S: AppEvent::Tick
        V-->>L: SpectrumFrame (independent rate)
        L->>R: render(&AppState)
    end
    U->>I: q
    I->>L: Command::Quit
    L->>P: PlayerCommand::Shutdown
    L->>R: restore terminal (RAII + panic hook)
```

### 3.3 Adaptateur `Player`

```mermaid
classDiagram
    class Player {
        <<trait>>
        +load(PlaybackResource) Result~_,PlayerError~
        +play() +pause() +resume() +toggle_pause() +stop()
        +seek_to(Duration) +seek_by(f64)
        +next() +previous()
        +set_volume(Volume) +volume()
        +status() +position() +duration()
        +tick(Duration) +drain_events() Vec~PlayerEvent~ +shutdown()
    }
    class SimulatedPlayer
    class MpvPlayer
    Player <|.. SimulatedPlayer
    Player <|.. MpvPlayer
```

`PlayerCommand` · `PlayerEvent` · `PlaybackStatus` · `PlayerError`. Core **sans
mpv**. Échec playback ≠ crash TUI.

### 3.4 Cycle de vie mpv (M2 ; conçu, non implémenté)

```mermaid
stateDiagram-v2
    [*]-->NotStarted
    NotStarted-->Spawning
    Spawning-->WaitingForSocket
    WaitingForSocket-->Connected
    Connected-->Idle
    Idle-->Loading
    Loading-->Playing
    Loading-->Error
    Playing-->Paused
    Paused-->Playing
    Playing-->Ended
    Playing-->Error
    Playing-->Disconnected
    Disconnected-->Reconnecting
    Reconnecting-->Connected
    Reconnecting-->Recovering
    Recovering-->Spawning
    Playing-->UnexpectedExit
    UnexpectedExit-->Recovering
    Playing-->ShuttingDown
    Idle-->ShuttingDown
    ShuttingDown-->CleanedUp
    CleanedUp-->[*]
```

Spawn argv **sans shell** ; `--idle --no-video --audio-display=no --no-terminal
--really-quiet --input-ipc-server=<sock privé>` ; JSON `request_id` ;
`observe_property` ; `end-file`/`file-loaded`/`playback-restart` ;
**timeout** ; **reconnect+backoff** ; **`try_wait`** ; **kill+respawn** ;
**cleanup/Drop** ; **thread player + canaux** (ne pas bloquer l'UI). 

### 3.5 Modèle de données

```mermaid
classDiagram
    class Track { id title artists album duration source kind provider }
    class QueueEntry { id track }
    class Playlist { id name entries }
    class Source { Mock|Local|YouTube|Radio|Other }
    class ProviderData { Mock|Local|... }
    class PlaybackResource { kind target duration temporary }
    Track --> Source
    Track --> ProviderData
    QueueEntry --> Track
    Playlist --> QueueEntry
```

Ids **newtype** (`TrackId`,`QueueEntryId`,`PlaylistId`,`SourceId`). **QueueEntry ≠
Track**. **métadonnées communes ≠ provider**. `PlaybackResource` (`Mock|File|Url|
Stream`, `temporary`, `expiry` later). `Source`/`PlaybackResource` séparés. 

### 3.6 Zones UI responsives (conceptuel)

```text
┌ sources ┬──────── search/results/library ────────┬ queue ┐
│ ...     │ ...                                    │ ...   │
├─────────┴────────────────────────────────────────┴───────┤
│ bottom: title·status·progress·volume·next/prev·SPECTRUM  │
└───────────────────────────────────────────────────────────┘
```

Breakpoints : `Full` / `TwoPane` / `Single` / `TooSmall`. Reorganisation, pas
tailles fixes. Tronquage. 

### 3.7 Pipeline visualizer (indépendant ; cadence découplée)

```mermaid
graph LR
    PB[audio]-->CAP[capture per-app PipeWire / PCM tap / CAVA later]
    CAP-->PCM-->WIN[window+hop]-->FFT[rustfft later]
    FFT-->BANDS[log bands·dBFS·bass]-->SMOOTH[EMA attack/decay]
    SMOOTH-->FRAME[SpectrumFrame]-->RENDER[renderer latest @ TUI FPS]
    SIM[SimulatedSpectrum M1 labelled]-.->FRAME
```

---

## 4. Proposition d'organisation des modules

### 4.1 Arbre (crate unique ; M1 créé ; later différé ; rien de prématuré)

```
src/
  lib.rs main.rs app.rs
  core/{mod,error,event,model,player,queue,spectrum,state,update}.rs   (pure)
  input/{mod,keymap}.rs
  ui/{mod,layout,theme,widgets}.rs
  player/{mod,simulated}.rs          (+ mpv.rs later M2)
  visualization/{mod,simulated}.rs   (+ pipewire/cava/fft later M7)
  sources/*.rs                       (later M4/M5/M6; trait Source later)
  config/*.rs                        (later M3; TOML+serde)
  persistence/*.rs                   (later M8; SÉPARÉ)
docs/adr/0001-modular-monolith.md docs/PLAN.md README.md
```

`#![forbid(unsafe_code)]`. `core` ne `use ratatui|crossterm|mpv`. 

### 4.2 `core` pur

`AppState` single-owner · `PlaybackState` · `PlaybackStatus(Stopped|Loading|
Playing|Paused|Buffering|Ended|Error)` · `update→Effects` · `Volume(0..=100)`. 

### 4.3 Adaptateur `Player` (req. 6)

Trait §3.3. `PlayerCommand`/`PlayerEvent`. `SimulatedPlayer` (M1, **simulated**,
injection d'erreur) ; `MpvPlayer` (M2, même trait). **next/previous** supportés
(queue-level + `NextRequested`). **Pas de mpv dans core.** Process lifecycle §3.4.
**No shell. Timeouts. Reconnection. Cleanup. Recovery. Failure→event, no crash.**

### 4.4 Modèle de données (req. 7)

§3.5. `Track`/`QueueEntry`/`Playlist`/`Source`/`PlaybackResource`. **`Source`
trait seulement si 2e impl.** `ProviderData`. `PlaybackResourceKind`. yt-dlp
isolé (M5). URLs temporaires/indisponible/cancellation (M5). 

### 4.5 Événements (req. 5)

`InputEvent→Command→AppEvent→update→Effects→PlayerCommand→PlayerEvent`. `Tick`.
`Resize`. `update` pur. **pas d'état partagé mutable.** responsive. 

### 4.6 UI / thèmes / clavier (req. 8,9)

Zones §3.6. **Thèmes centralisés** `dark|light|adaptive|custom(later)`. 
**Fallbacks** `NO_COLOR`,`TERM=dumb`,pas truecolor,pas Unicode,taille. 
**Vim + flèches** table ; `Command`. `[keys]` future. 

### 4.7 Faisabilité visualizer (req. 10)

Spectre **≠ beat detection**. **Spectre prioritaire.** Indépendant. Cadence
découplée. Barres verticales. Réponse grave. Lissage. M1 simulé étiqueté. 

**Analyse seulement cette app ?** Linux/PipeWire **oui** `[Recommandation +
hypothèse]` (noeud privé + monitor / target mpv ; sortie préservée ; pas
portable). PulseAudio possible. Cross-platform `SpectrumSource` par OS. 
**Le plus portable : tap PCM mpv in-process.** 

| Approche | Per-app | Dép. sys. | Portable | CPU/lat. | Maint. |
|---|---|---|---|---|---|
| **CAVA** | via routing | CAVA+FFTW+PipeWire/Pulse/ALSA/PortAudio/JACK | faible | process séparé | moyenne |
| **PipeWire per-app** | **oui** | pipewire+utils+lib | Linux | basse | moyenne |
| **in-process FFT** | si on possède capture | **rustfft** pur | core portable | borné | moyenne-haute |
| **mpv processing** | inhérent | aucun | partout | — | basse | **insuffisant seul** |

**Recommandation :** `SpectrumSource` ; **1re réelle = in-process FFT rustfft
sur PCM per-app (PipeWire Fedora + sortie préservée)** ; **CAVA fallback**. 
mpv `af=lavfi/asplit/--ao=pcm`, `showspectrum`=vidéo, **pas de spectre IPC
prêt**. **M1 simulé.** 

### 4.8 Dépendances (req. stack) + **Tokio**

M1 minimal `ratatui`+`crossterm`. Ajouté `serde`+`toml` (M3). `thiserror`/`anyhow`.
`tracing`. `serde_json`(M2). `tempfile`(M2). `rustfft`(M7). `dirs`(M3). 
**Pas `libmpv`. Pas shell. Lockfile. clippy/deny.** 

**Tokio :** **NON M1** (`std::thread`+mpsc+`poll`). Reconsidéré **M2** (mpv IPC +
yt-dlp + reconnexion + cancellation + concurrence). Si oui `tokio`+`mpsc`+
`oneshot`+`CancellationToken`, `update` reste pur, `render` sync, pas de lock
across await. **Défaut : threads.** 

### 4.9 Configuration TOML (req. 11 ; **pas M1**, M3)

`$XDG_CONFIG_HOME/<app>/config.toml`. `serde`. `[theme]`,`[keys]`,`[audio]`,
`[visualizer]`,`volume`,`[queue]`,`[playlists]`. défauts ; unknown rejetés. 
**persistance queue/playlist séparée M8 ; pas prématuré.** 

### 4.10 Sécurité (req. 12)

`#![forbid(unsafe_code)]` · erreurs explicites · pas de panic au-delà boundary ·
`catch_unwind`+restore · **pas shell** (argv, pas `sh -c`, `--`, no shell
interp.) · timeouts+kill · socket privé+unlink · reap · pas secrets logs ·
anonymous where supported · **pas DRM bypass** · **pas abonnement payant** ·
ToS YouTube (M5, pas conseil juridique) · pas de réseau M1. 

### 4.11 Tests (req. 12,13)

Unit (update,keymap,queue,layout,theme,volume,spectrum,`SimulatedPlayer`,
no-crash) · adapter integration `SimulatedPlayer` · `#[ignore]` mpv (M2) ·
no-shell subprocess (M5) · pty restauration + resize + small + scénario ·
**M1 : 38 verts** · `cargo fmt`+`check`+`clippy`+`test`. **Pas de revendication
sans exécution.** 

---

## 5. Roadmap avec milestones et critères d'acceptation

Chaque milestone : **objectifs · fichiers · décisions · tests · résultats
réels.** `cargo fmt`,`cargo check`,`cargo test`. Honnête
`Verified/Failed/Not implemented`. **Pas de réécriture sans justification.**

### M0 — Fondations + ADRs `[fait]`

Scaffold `~/Documents/Code/termPlay` ; `Cargo.toml` 2024 ; lib+bin ;
`.gitignore` `/target` ; `Cargo.lock` ; README ; **ADR-0001** ; baseline verte ;
**crates.io vérifié**. **Résultats :** `cargo fmt/check/test` OK ; commit. 

### M1 — PREMIER MILESTONE `[fait + vérifié]` (req. 14)

**Périmètre :** **aucun** YouTube/yt-dlp/source externe/réseau/mpv réel. 
Ratatui · état central · événements · **Vim+flèches** · **layout hybride
responsive** · **mock tracks** · **queue** · **lecture simulée** · **progress** ·
**volume** · **spectre simulé** · **thème adaptatif** · **arrêt propre**. 
`SimulatedPlayer:Player`. **Étiqueté SIMULATED.** Remplaçable mpv sans réécriture. 

**Fichiers :** §4.1. **Décisions :** §2.4,§4.2-4.8. 

**Résultats réels :** `cargo fmt`✓ · `cargo fmt --check`✓ · `cargo check` 0
warn✓ · `cargo test` **38/0**✓ · `cargo clippy --all-targets` 0 warn✓ · pty
**exit 0 + `\x1b[?1049l` + `\x1b[?25h` + no-panic + SIMULATED + spectrum
simulated + terminal too small + live SIGWINCH resize + help + animation**✓ ·
commit `b0d377a`. 

**Critères d'acceptation (req. 15)** (rapport complet dans
`docs` historique + commit) :

| # | Critère | Statut |
|---|---|---|
| 1 Compilation | Verified |
| 2 Startup | Verified |
| 3 Navigation Vim+arrows+focus | Verified |
| 4 Queue selection | Verified |
| 5 Simulated playback transitions | Verified |
| 6 Progress updates | Verified |
| 7 Spectrum animation | Verified (simulated) |
| 8 Terminal resizing | Verified (incl. live) |
| 9 Small-window behavior | Verified |
| 10 Terminal restoration | Verified (normal-quit; panic-hook implémenté) |
| 11 Relevant automated tests | Verified (38) |
| 12 Playback failure no crash | Verified |
| 13 Volume | Verified |
| 14 Adaptive theme + fallbacks | Verified |
| 15 `?` help / `/` hook | Verified(hook) / **Not implemented** filtering |
| — Panic injection restauration | Not separately tested |
| — Human interactive session | Not counted (pty auto) |

**Not implemented M1 :** audio réel, mpv, yt-dlp, YouTube, radio, sources,
`Source`, spectre réel, beat, TOML, persistence, recherche filtrante, async,
push. 

### M2 — `MpvPlayer` + mpv JSON IPC + sources locales

`MpvPlayer:Player` ; spawn argv ; socket ; `request_id` ; `observe_property` ;
**timeouts** ; **reconnection** ; **unexpected termination** ; **cleanup** ;
**recovery** ; **no crash** ; local files ; **même trait, pas de réécriture**. 
`#[ignore]` integration mpv. `dnf install mpv`. 

**Statut M2 : implémenté + vérifié.** `src/player/{mpv,ipc}.rs`, `src/sources/local.rs`,
`src/player/mod.rs`, `src/sources/*`, `src/lib.rs`, `tests/mpv_real.rs`, `Cargo.toml` (+`serde_json`).
**mpv v0.41.0 vérifié.** `MpvPlayer` **thread player + `mpsc`, pas d'`Arc<Mutex>`, pas d'async**,
méthodes sync non bloquantes, `drain_events`, cache local, **no shell**, `--no-video --audio-display=no`,
socket privé, timeouts, `request_id`, `observe_property` (id **entier**), `loadfile` `File`,
`Mock` rejeté, `PlayerEvent::{Started,DurationKnown,PositionChanged,Buffering,Paused,Resumed,VolumeChanged,TrackEnded,Error,ProcessTerminated,Reconnected}`,
`end-file`, `try_wait`, respawn borné + restauration, `quit`+kill+reap+unlink+join+`Drop`, **no-crash**.
**`SimulatedPlayer` reste ; app par défaut inchangée (M1) ; `MpvPlayer` remplaçable sans réécriture UI/état.**
**Pas M3.** 

**Résultats réels :** `cargo fmt --check`✓ · `cargo check` 0 warn✓ · `cargo clippy --all-targets` 0 warn✓ ·
`cargo test` **47/0 (+1 ignored)**✓ · `cargo test --test mpv_real -- --ignored` **1/1 VERT contre mpv 0.41.0**
(IPC + `Started` + `DurationKnown(1s)` + `PositionChanged`, `got_error=false`, cleanup). 
**Bugs trouvés+corrigés :** `return resp` jetait lignes IPC ; `observe_property` id `1.0`→`u64`. 
**Sortie audio audible non revendiquée** (pas de périphérique son garanti ; brut mpv séparé OK). 
**Non vérifié :** reprise respawn réelle, `ProcessTerminated` réel. **App pas câblée mpv.** 


### M3 — TOML + thèmes + keymap structure

`[theme]`,`[keys]`,`[audio]`,`[visualizer]`,`volume` ; XDG ; serde ; adaptive +
custom later. 

**Statut M3 : implémenté + vérifié.** `src/config/*`, `src/input/keymap.rs` (+`Keymap`), `src/core/state.rs`, `src/ui/*`, `src/app.rs`, `src/lib.rs`, `Cargo.toml` (+`serde`,`toml`).
**TOML** `$XDG_CONFIG_HOME/termplay/config.toml` ou `~/.config/termplay/config.toml` ; `serde` ; `toml` ; `deny_unknown_fields` ; défauts ; **rien écrit auto** ; `volume` clamp ; `[theme] name=dark|light|adaptive` + `no_color` + `unicode` + `NO_COLOR`/`TERM=dumb`/`COLORFGBG`/truecolor ; `[keys]` `Keymap` Vim+flèches défauts + remap subset ; `[audio].device` **scaffold pas forcé mpv** ; `[visualizer] enabled/bars` appliqués, `fps_cap` scaffold, `simulated` **forcé vrai + label**. 
**Custom themes later. `Source` M4. Pas persistence M8. Pas M4.** 

**Résultats réels :** `cargo fmt --check`✓ · `cargo check`✓ · `cargo clippy --all-targets`✓ · `cargo test` **55/0 (+1 ignored)**✓ · `cargo test --test mpv_real -- --ignored`✓ · **pty + `XDG_CONFIG_HOME` TOML réel : `volume=33` rendu, `[keys] quit="x"`, `[theme]`, restauration, no-panic**✓. Unit config/keymap. **Pas `[audio].device` mpv, pas `fps_cap`, pas custom, pas persistence.** 

### M4 — `Source` trait + local library

2e impl → **`trait Source`.** `PlaybackResource`. 

**Statut M4 : implémenté + vérifié.** `src/sources/{source,local}.rs`, `src/sources/mod.rs`, `src/app.rs`.
**`sources::Source`** objet-safe : `id`, `origin`, `tracks`, `resolve` ; `SourceError`. **`MockSource` + `LocalSource`.** `core::model::Source` enum d'origine **gardé**. 
`LocalSource::new(dir)`, scan non récursif trié canonicalisé no shell ; app **`Source::tracks`** (`TERMPLAY_MUSIC_DIR`, `unwrap_or_default`, no-crash) ; `Source::resolve`. **Track≠QueueEntry≠Playlist≠Source≠PlaybackResource** ; commun ≠ `ProviderData`. 
**Cancellation :** `resolve` sync local ; playback `Stop/Shutdown` ; async source cancel M5. **Pas M5.** 

**Résultats réels :** `cargo fmt --check`✓ · `cargo check`✓ · `clippy`✓ · `cargo test` **57/0 (+1 ignored)**✓ · `cargo test --test mpv_real -- --ignored`✓. Unit source. 

### M5 — YouTube via yt-dlp (audio-only ; anonymous where supported)

yt-dlp isolé ; argv ; `--` ; **`bestaudio`** ; pas vidéo/images ; URLs
temporaires ; indisponible ; cancellation ; rate-limit ; bandwidth ; **pas DRM
bypass** ; **pas abonnement payant** ; ToS. 

**Statut M5 : implémenté + vérifié (sauf YouTube live).** `src/sources/{youtube,ytdlp}.rs`, `src/sources/mod.rs`, `src/core/model.rs`, `src/player/mpv.rs`, `tests/ytdlp_real.rs`.
**`Source::YouTube`. `ProviderData::YouTube`. `sources::ytdlp::YtDlp`.** `YT_DLP_PATH`. **no shell, `--no-config --no-cache-dir --no-cookies --no-warnings --no-playlist --no-video --skip-download --dump-single-json -f bestaudio --`, `--`, timeout+kill+reap, cancellation `Cancellation`, `Unavailable`, `temporary`, no infinite retry. `parse_audio_resource`. no DRM (`has_drm`/`is_private`/`availability`). no paid. mpv `--ytdl=no`.** app M1-M4 inchangé. `yt-dlp` **vérifié 2026.10.21**. 
**Résultats :** `cargo fmt/check/clippy`✓ · `cargo test` **64/0**✓ · `ytdlp_real --ignored` **3/3**✓ (available, argv, cancellation, optional web url skip). **NOT verified : DRM/paid, rate-limit réel, `termplay install`, vendoring.** 

**M5.1 YouTube search + playlist + app `/` : implémenté + vérifié.** `YtDlp::search` `ytsearchN`, `--flat-playlist`, `parse_tracks`, `resolve_playlist` `Playlist`, `Source::search`, `YouTubeSource::search_limit/resolve_playlist`, `ProviderData::YouTube`, `update` no "not implemented", `app::on_search`. **Chanson LIVE vérifié `yt-dlp ytsearch1/rust` + `YtDlp::search` + pty TUI `/rust`.** **Playlist parsing ; live playlist URL non testé.** `/` `list=`. `no shell`, no DRM/paid. `yt-dlp` synchrone app. 
**`termplay install` + full self-contained mpv+yt-dlp : PAS implémenté.** `yt-dlp` local nu no + `file://` no (sécurité). 

### M6 — Internet radio

streams ; ICY. 

**Statut M6 : implémenté + vérifié (pas stream live).** `src/sources/radio.rs`, `src/sources/mod.rs`, `src/core/model.rs`, `src/core/player.rs`, `src/player/{mpv,ipc}.rs`, `src/core/update.rs`.
**`RadioSource`. `Source::Radio`. `ProviderData::Radio`. `PlaybackResourceKind::Stream`.** `PlaybackResource temporary`, no duration. `no shell`. unsupported scheme rejected. `Unavailable`. no scraping/directory. no paid/DRM. cancellation `Stop/Shutdown`. 
**`mpv --no-video --audio-display=no --icy-metadata`.** `observe metadata`. **`PlayerEvent::StreamTitle`.** 
**Résultats :** `fmt/check/clippy`✓ · `cargo test` **67/0**✓. Unit. **NOT verified live radio stream. app not wired.** **Pas M7.** 

### M7 — Visualizer réel

`SpectrumSource` ; PipeWire per-app (+sortie) ; `rustfft` ; Hann ; log bands ;
dBFS ; EMA ; grave ; CAVA fallback ; indépendant ; retirer « simulated ». 
**Non démarré.** 

### M8 — Persistence + search + help + polish

**persistence queue/playlist séparée** ; `/` ; `?` ; `[keys]` ; fiabilité ;
packaging. **Non démarré.** 

### Registre de risques `[Recommendation]`

Greenfield/verrouillage · mpv IPC (races,EOF,reasons,timeout,reconnect,cleanup,
no-crash) · URLs temporaires/provider/yt-dlp · sécurité+ToS · visualizer
per-app/portabilité/CPU · variance terminal/fallbacks · scope creep/abstraction
prématurée · concurrence · async · audio-only · **honnêteté**. 

### Anti-sur-ingénierie (explicite)

Pas workspace M1 · pas Tokio M1 · pas `Source`/`SpectrumSource`/plugins · pas
async · pas DB/persistence précoce · pas custom themes M1 · pas YouTube/radio/
visualizer-réel M1 · pas `libmpv` · pas shell · `update` pur · core pur. 

---

## Facts vs Assumptions vs Recommendations (récap)

- **[Fact]** §1.1 + résultats M1. **[Assumption]** §1.3. **[Recommendation]** §1.4,§2,§4,§5. 
- **Rien de plus implémenté par cette doc.** M1 réelle + vérifiée ; **pas de M2 sans approbation.**
