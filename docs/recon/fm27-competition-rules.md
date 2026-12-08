# FM27: where the game keeps a competition's match rules

How many substitutes a team names and uses, and in how many stoppages: what a competition's Rules screen shows as
"5 subs can be used in 3 stoppages, from a maximum of 9 named". Found on the Windows Steam build 26797085, on a save in
July 2038 (Leicester City in League One). Only the leagues are known; see the end for cups.

## A rule set, not the numbers

A competition does not keep these numbers. Each league's settings (`sicomps::LEAGUE_SETTINGS`, see
[fm27-prize-money.md](fm27-prize-money.md)) name a **rule set** by a byte at `+0x146`, after the date at `+0x140`
(`01 00 6c 07 02 02 <rule set>`). Leagues with the same rules share one:

| Rule set | Leagues on the save | Named subs on the Rules screen |
| --- | --- | --- |
| `0x3a` | Premier League, Championship, Ligue 1, Ligue 2, Bundesliga, Bundesliga 2, MLS, Swiss Super League | 9 |
| `0x38` | League One, League Two | 7 |
| `0x3d` | Spanish First Division (LaLiga), Eredivisie, Portuguese Premier League, Brazilian state leagues | 12 |
| `0x3b` | Turkish Super League | 10 |
| `0x49` | Italian Serie A | 15 |
| `0x14` | National League, North and South | 7 |

All showed 5 subs in 3 stoppages. Where the rule sets themselves keep their numbers is not known: no table indexed by
the rule set was found in the plugin's data or the heap, by pointers or as flat records, so the game may well work
them out in code.

Two bytes of the settings that look like rules are not what the Rules screen shows: `+0xCA` (5 in nearly every
league, 6 in the Serie C groups) and `+0xD2` (9 for the Premier League, 12 for the Championship and League One, 0 for
most). Changing them, Ligue 1's to 6 and 9, left its Rules screen as it was.

## Each fixture keeps its own copy

A fixture (`sicomps::FIXTURE`, 25,258 on the save) copies the rule set when it is scheduled, at `+0x3e`; its
competition is at `+0x20` (a `db::FIXTURE_NAME`) and `+0x18` there (the `db::COMP`, its UID at `+0x0C`). The match's
squad selection follows the fixture's copy, not the league's: with League One's settings changed, the Rules screen
showed the new rules at once, and Leicester's next League One match still allowed 7 substitutes, after a save and a
reload too.

## Changing them

Done on the save, by hand, with the game's approval each time:

1. League One's settings `0x38 -> 0x3a`: its Rules screen showed 9 named; put back.
2. The Premier League's, the Championship's and League One's settings to `0x3d` (LaLiga's): their Rules screens showed
   12 named, and kept them through a save and a reload.
3. Their 1,849 fixtures' `+0x3e` to `0x3d` (370 Premier League, 506 Championship, 973 League One): Leicester's next
   League One match then allowed 12 substitutes.

Not known yet:
- whether the next season's stages and fixtures take the database's rule set again (most likely, as the game makes a
  season's stages and settings when it sets them up);
- whether a rule set changes more than the substitutes (foreign players, squad registration);
- where cups keep theirs: `sicomps::CUP_SETTINGS` (0xF0 bytes), the cup stages and the competition hold nothing that
  looks like a rule set. Until it is found, a cup's rules change only in the fixtures already made: its later rounds
  are scheduled after each draw, most likely with its own rule set again.

## Cups

A cup's fixtures keep a rule set at `+0x3e` as a league's do. On the save: the FA Cup and the EFL Trophy `0x38`, the
Carabao Cup `0x3a`, the Spanish Super Cup `0x4f`, the Spanish Federation Cup `0x45` (5 subs in 3 stoppages from 11
named). The Copa del Rey (in the game "Spanish Cup") had no fixtures yet in July; its Rules screen shows what the
Super Cup's does, 5 subs from 11 named with an extra stoppage and substitute in extra time, so `0x4f` stands for it.

The FA Cup's 32 fixtures and the Carabao Cup's 8 that were scheduled then were set to `0x4f`.
