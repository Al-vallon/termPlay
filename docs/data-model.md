# Data model

The core model represents media independently of how it was discovered or played. Shared metadata stays in the domain model; provider-specific fields remain isolated in `ProviderData`.

## Main types

| Type | Meaning |
| --- | --- |
| `Track` | Common metadata such as title, artists, album, duration, source, and media kind, plus a provider-specific payload. |
| `QueueEntry` | One occurrence of a track in a queue. It has its own identity, so the same track can appear more than once. |
| `Playlist` | A named collection of queue entries. |
| `Source` | The origin category of a track: mock, local, YouTube, radio, or another named origin. This is a domain enum, not the source-adapter trait. |
| `ProviderData` | Source-specific details such as a local path, YouTube video ID and URL, or radio stream URL. |
| `PlaybackResource` | The concrete target passed to a player, with a resource kind, optional duration, temporary-URL marker, and optional video/audio-track settings. |

Identifiers use distinct newtypes (`TrackId`, `QueueEntryId`, `PlaylistId`, and `SourceId`) to prevent accidental interchange.

```mermaid
classDiagram
    class Track {
        TrackId id
        String title
        Vec~Artist~ artists
        Option~String~ album
        Option~Duration~ duration
        Source source
        ProviderData provider
    }
    class QueueEntry {
        QueueEntryId id
        Track track
    }
    class Playlist {
        PlaylistId id
        String name
        Vec~QueueEntry~ entries
    }
    class PlaybackResource {
        PlaybackResourceKind kind
        String target
        Option~Duration~ duration
        bool temporary
    }
    Track --> ProviderData
    QueueEntry --> Track
    Playlist --> QueueEntry
```

## Track and queue identity

A track identifies media and its metadata. A queue entry identifies a particular placement of that media in a playback order. Keeping these identities separate supports repeated tracks without conflating queue position with library identity.

## Playback resources

A player consumes a `PlaybackResource`, not a `Track` or `QueueEntry`. The conversion from a queue entry is handled at the application boundary using its provider data. Resource kinds currently include mock, file, URL, and stream targets. URLs returned by YouTube resolution are marked temporary because they may expire.

Targets are passed to adapters as data. They are not shell command fragments.

## Source categories and adapters

`core::model::Source` records provenance. `sources::Source` is a separate trait for listing, resolving, and optionally searching tracks. Keeping the two concepts separate avoids putting adapter behavior or provider types into core state.

## Persistence

The model defines playlists, but queue and playlist persistence is not provided by the configuration loader. Configuration and library/playback persistence are separate concerns.
