# Bestiary Endpoint

> Parent: [interfaces/http-api](../http-api.md)

What an account has killed (`DG-106`; behavior:
[behaviors/crystal-tower.md](../../behaviors/crystal-tower.md)). The game loop writes the counts
when a fight is won. No request can change them.

## GET /v1/bestiary

**Response `200`**

```json
{
  "data": [
    {
      "creature": "forest_bloom_stalker",
      "killed": 12,
      "boss": false,
      "lives_in": ["field", "forest"],
      "hurt_by": ["SLASH", "PIERCE", "FIRE"],
      "shrugs_off": ["BLUNT", "WATER", "EARTH"],
      "immune_to": [],
      "healed_by": [],
      "winds_up": "Briar Pounce!"
    }
  ]
}
```

| Field | Type | Description |
|-------|------|-------------|
| creature | string | The creature's kind, or the boss's own key for a boss. |
| killed | integer (int32, >= 1) | How many this account has been in a won fight against. |
| boss | boolean | Whether `creature` is a boss's key. |
| lives_in | string[] | The biomes it lives in. Empty for one that belongs to a place of its own. |
| hurt_by, shrugs_off, immune_to, healed_by | DamageType[] | The damage types it takes more from, less from, nothing from, and is mended by. |
| winds_up | string | What it shouts as it winds up its heavy blow. `""` for a boss, whose moves are its own. |

**Only what was killed is in the answer.** There is no total and no locked row, because either
would tell a player about something they have not met, the hidden boss included (CANON D29).

| Status | Code | When |
|--------|------|------|
| 200 | | Always, for a signed-in caller. `data` is empty for a new account. |
| 401 | `unauthorized` | Missing or invalid session token. |
