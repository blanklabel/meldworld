# The Crystal Tower

**Source:** [lore/city-institutions.md](../lore/city-institutions.md) (the Archivists). **Status:**
built (`DG-105`, `DG-106`).

The Archivists' library is a district of the Last City where a player looks things up. It is a
counter like the others, on the east side of the square, and everything in it is for reading. The
tower is one crystal, far taller than anything else in town: its top is never in the picture, and it
thins for whoever walks behind it.

## Its pages

- **Fighting:** how the turn bar, heavy blows, the five orders, rows, weaknesses, good blows and
  dying work, then the trapped rooms.
- **Conditions:** what each one does, the badge it wears in a fight, and what lifts it.
- **Supplies**, **Materials**, **Classes:** everything in those registries, under headings. A supply
  says what it does in numbers (`UX-50`).
- **Bestiary:** what this account has killed.

A page reads the registry that owns a thing, so a new potion or material is in the library the day
it is added. A test fails when a condition has no entry.

## The bestiary

- A creature is written down when a fight against it is **won**, once for every body in the fight
  and for every player who was in it. A boss is kept under its own name.
- An entry says how many, where it lives, what it is hurt more by, shrugs off, is untouched by and
  mended by, and what it shouts as it winds up its heavy blow.
- **Nothing that has not been killed is named or counted.** The page never says how many are
  missing, so it gives away neither a boss nor the All-Father (CANON D29).
- The counts are kept with the account and nothing resets them. They started with `DG-106`, so
  earlier kills are not in them.

Data: [`GET /v1/bestiary`](../interfaces/http-api/bestiary.md).
