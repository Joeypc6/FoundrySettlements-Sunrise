# Data-only tabs (#469)

A datapack adds a read-only list tab with one file, `data/<ns>/foundry_ui/tabs/<name>.json`:

```json
{
  "window": "colony",
  "icon": "stats",
  "title": { "literal": "Overview" },
  "order": 850,
  "rows": [
    { "source": "header", "text": { "literal": "Colony" } },
    { "source": "stat", "stat": "colonists" },
    { "source": "rule", "rule": "raids_enabled", "label": { "literal": "Raids" } },
    { "source": "events" }
  ]
}
```

- `window`: `colony` (town hall), `hut` or `colonist`.
- `icon`: `family`, `happiness`, `info`, `inventory`, `main`, `requests`, `settings`, `stats` or `workers`.
- `title`, `text`, `label`: a lang key (from a resource pack), or `{ "literal": ".." }`; at most 64 characters.
- `order`: the place among the window's data tabs. They share the last rail entry, More.
- `rows` (at most 100), by `source`:
  - `header`, `text`: needs `text`.
  - `stat`: `colonists`, `cap`, `beds`, `guards`, `mood`, `fed`, `wealth`, `day`, `meal_target` or `researching`; optional `label`.
  - `rule`: a `/foundry config` key; optional `label`.
  - `events`: the town hall's recent events.

The tab's id is the file's id. A window shows at most 4 data tabs, taken in id order. A file with an unknown icon, rule, source or
field, or a `foundry_settlements` lang key missing from `en_us` or `de_de`, is skipped with a warning in the server log.
`/reload` picks up changes. The tabs have no buttons, and nothing is saved.
