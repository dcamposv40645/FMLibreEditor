import { useCallback, useContext, useEffect, useMemo, useState } from "react";
import { call } from "./api";
import { describeError } from "./format";
import { competitionsText as text } from "./labels";
import type { CompetitionRules, RulesReport } from "./types";
import { EditorContext } from "./useProfileEditing";

/**
 * How many substitutes each rule set lets a team name, as the Rules screens of a save showed them (Steam build
 * 26797085, July 2038; see docs/recon/fm27-competition-rules.md). Every one let 5 be used, in 3 stoppages. The game
 * does not say where it keeps these numbers, so a rule set not listed shows its code alone.
 */
const NAMED: Partial<Record<number, number>> = {
  0x14: 7,
  0x38: 7,
  0x3a: 9,
  0x3b: 10,
  0x3d: 12,
  0x3f: 9,
  0x45: 11,
  0x49: 15,
  0x4f: 11,
};

/** The rule set a competition plays by: its league settings', else the one most of its matches have. */
const current = (rules: CompetitionRules): number | null => rules.ruleSet ?? rules.fixtures[0]?.ruleSet ?? null;

const code = (ruleSet: number) => `0x${ruleSet.toString(16).padStart(2, "0")}`;

/** "Rule set 0x3d · 12 named", or the code alone where the number is not known. */
function describe(ruleSet: number): string {
  const named = NAMED[ruleSet];
  return named === undefined ? text.ruleSet(code(ruleSet)) : `${text.ruleSet(code(ruleSet))} · ${text.named(named)}`;
}

interface CompetitionsViewProps {
  /** Bumps when the game data was read again: the competitions are read again too, once shown. */
  version: number;
  active: boolean;
}

/**
 * The Competitions view: every competition with its match rules, and a competition given another's. The competitions
 * are read when the view is first shown (a few seconds), and again after the game data is read again.
 */
export function CompetitionsView({ version, active }: CompetitionsViewProps) {
  const { editable, readOnlyNote, onEdited } = useContext(EditorContext);
  const [rules, setRules] = useState<CompetitionRules[] | null>(null);
  const [readFor, setReadFor] = useState<number | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<number | null>(null);
  const [source, setSource] = useState<string>("");
  // The competitions kept on another's rules, by UID, with the rule set; whether Apply keeps them.
  const [kept, setKept] = useState<Record<string, number>>({});
  const [keep, setKeep] = useState(true);

  const read = useCallback(async () => {
    setBusy(text.reading);
    setError(null);
    try {
      setRules(await call<CompetitionRules[]>("competition_rules"));
      setKept(await call<Record<string, number>>("kept_competition_rules"));
      setReadFor(version);
    } catch (e) {
      setError(describeError(e));
    } finally {
      setBusy(null);
    }
  }, [version]);

  // Read when first shown, and again once shown after the game data was read again.
  useEffect(() => {
    if (active && readFor !== version && busy === null && error === null) {
      void read();
    }
  }, [active, readFor, version, busy, error, read]);

  const shown = useMemo(() => {
    const words = query.toLocaleLowerCase().split(/\s+/).filter(Boolean);
    return (rules ?? []).filter((r) => words.every((word) => r.competition.name.toLocaleLowerCase().includes(word)));
  }, [rules, query]);

  // For each rule set, the competitions that play by it, to say which share a competition's rules.
  const byRuleSet = useMemo(() => {
    const map = new Map<number, string[]>();
    for (const r of rules ?? []) {
      const set = current(r);
      if (set !== null) {
        map.set(set, [...(map.get(set) ?? []), r.competition.name]);
      }
    }
    return map;
  }, [rules]);

  const target = rules?.find((r) => r.competition.uid === selected) ?? null;
  // The competitions whose rules the selected one can take: every other that plays by a rule set, by name.
  const sources = useMemo(
    () =>
      (rules ?? [])
        .filter((r) => r.competition.uid !== selected && current(r) !== null)
        .sort((a, b) => a.competition.name.localeCompare(b.competition.name)),
    [rules, selected],
  );

  const apply = async () => {
    const from = sources.find((r) => String(r.competition.uid) === source);
    const ruleSet = from && current(from);
    if (!target || ruleSet === null || ruleSet === undefined) {
      return;
    }
    setBusy(text.applying);
    setError(null);
    setMessage(null);
    try {
      const report = await call<RulesReport>("set_competition_rules", { uid: target.competition.uid, ruleSet, keep });
      const name = target.competition.name;
      const changed = report.settings + report.fixtures > 0;
      setMessage(
        [changed && text.applied(name, report.settings, report.fixtures), keep && text.keptNow(name)]
          .filter(Boolean)
          .join(" "),
      );
      if (changed) {
        onEdited();
      }
    } catch (e) {
      setError(describeError(e));
    } finally {
      setBusy(null);
    }
    await read();
  };

  const stopKeeping = async () => {
    if (!target) {
      return;
    }
    setError(null);
    try {
      await call("stop_keeping_rules", { uid: target.competition.uid });
      setMessage(text.stopped(target.competition.name));
      setKept(await call<Record<string, number>>("kept_competition_rules"));
    } catch (e) {
      setError(describeError(e));
    }
  };

  const undo = async () => {
    setBusy(text.applying);
    setError(null);
    setMessage(null);
    try {
      const report = await call<RulesReport | null>("undo_competition_rules");
      setMessage(report ? text.undone(report.competition) : text.nothingToUndo);
      if (report) {
        onEdited();
      }
    } catch (e) {
      setError(describeError(e));
    } finally {
      setBusy(null);
    }
    await read();
  };

  if (!active) {
    return null;
  }

  return (
    <section className="competitions">
      <header className="competitions-head">
        <h2>{text.title}</h2>
        <p className="muted">{text.intro}</p>
        <p className="muted">{text.cupNote}</p>
        <p className="muted">{text.keptNote}</p>
      </header>

      <div className="toolbar">
        <label className="search">
          <input
            value={query}
            onChange={(e) => setQuery(e.currentTarget.value)}
            placeholder={text.search}
            spellCheck={false}
          />
        </label>
        <span className="count">{rules ? text.count(shown.length, rules.length) : ""}</span>
        <button type="button" onClick={() => void read()} disabled={busy !== null}>
          {text.read}
        </button>
        <button type="button" onClick={() => void undo()} disabled={busy !== null || !editable}>
          {text.undo}
        </button>
      </div>

      {busy && (
        <p className="profile-status" role="status">
          {busy}
        </p>
      )}
      {error && (
        <div className="banner" role="alert">
          {error}
        </div>
      )}
      {message && <p className="competitions-message">{message}</p>}

      {target && (
        <div className="competitions-change">
          <strong>{target.competition.name}</strong>
          <span className="muted">{current(target) === null ? text.noRules : describe(current(target)!)}</span>
          <label>
            {text.useRulesOf}{" "}
            <select value={source} onChange={(e) => setSource(e.currentTarget.value)} disabled={busy !== null}>
              <option value="">{text.pick}</option>
              {sources.map((r) => (
                <option key={r.competition.uid} value={String(r.competition.uid)}>
                  {r.competition.name} ({describe(current(r)!)})
                </option>
              ))}
            </select>
          </label>
          <label className="competitions-keep" title={text.keepTitle}>
            <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.currentTarget.checked)} />
            {text.keep}
          </label>
          <button
            type="button"
            className="primary"
            onClick={() => void apply()}
            disabled={busy !== null || !editable || source === ""}
            title={editable ? undefined : readOnlyNote}
          >
            {text.apply}
          </button>
          {kept[target.competition.uid] !== undefined && (
            <button type="button" onClick={() => void stopKeeping()} disabled={busy !== null}>
              {text.stopKeeping}
            </button>
          )}
        </div>
      )}

      <div className="table-wrap">
        <table className="grid competitions-grid">
          <thead>
            <tr>
              <th>{text.name}</th>
              <th>{text.rules}</th>
              <th className="num">{text.matches}</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((r) => {
              const set = current(r);
              const others = set === null ? [] : (byRuleSet.get(set) ?? []).filter((n) => n !== r.competition.name);
              const matches = r.fixtures.reduce((sum, f) => sum + f.count, 0);
              return (
                <tr
                  key={r.competition.uid}
                  className={r.competition.uid === selected ? "selected" : undefined}
                  onClick={() => {
                    setSelected(r.competition.uid);
                    setSource("");
                    setMessage(null);
                  }}
                >
                  <td>{r.competition.name}</td>
                  <td>
                    {set === null ? <span className="muted">{text.noRules}</span> : describe(set)}
                    {kept[r.competition.uid] !== undefined && (
                      <span className="competitions-kept" title={describe(kept[r.competition.uid])}>
                        {text.kept}
                      </span>
                    )}
                    {others.length > 0 && (
                      <div className="sub muted">
                        {text.sharedWith(others.slice(0, 3).join(", ") + (others.length > 3 ? "…" : ""))}
                      </div>
                    )}
                  </td>
                  <td className="num">{matches}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {rules && shown.length === 0 && <p className="empty">{text.empty}</p>}
      </div>
    </section>
  );
}
