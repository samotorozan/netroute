import { useEffect, useRef, useState } from 'react';
import { useI18n } from '../i18n';
import type { ProcessInfo, Target } from '../service/types';
import { TargetSwitch } from './AppTile';
import { SearchIcon } from './icons';
import { Monogram } from './Monogram';
import { Sheet } from './Sheet';

interface Props {
  load: () => Promise<ProcessInfo[]>;
  onAdd: (p: ProcessInfo, target: Target) => void;
  onClose: () => void;
}

export function AddAppDialog({ load, onAdd, onClose }: Props) {
  const { t, lang } = useI18n();
  const [list, setList] = useState<ProcessInfo[] | null>(null);
  const [query, setQuery] = useState('');
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let live = true;
    void load().then((l) => live && setList(l));
    searchRef.current?.focus();
    return () => {
      live = false;
    };
  }, [load]);

  const q = query.trim().toLocaleLowerCase(lang);
  const shown = (list ?? []).filter(
    (p) => !q || p.name.toLocaleLowerCase(lang).includes(q) || p.exe.toLocaleLowerCase(lang).includes(q),
  );

  return (
    <Sheet title={t.addApp} subtitle={t.addSubtitle} onClose={onClose}>
      <label className="search">
        <SearchIcon />
        <input
          ref={searchRef}
          type="search"
          placeholder={t.search}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </label>

      <ul className="proc-list">
        {list == null && <li className="muted proc-empty">{t.loading}</li>}
        {list != null && shown.length === 0 && <li className="muted proc-empty">{t.noMatch}</li>}
        {shown.map((p) => (
          <li key={p.exe} className="proc">
            <Monogram name={p.name} exe={p.exe} size={40} />
            <div className="proc__text">
              <span className="proc__name">{p.name}</span>
              <span className="proc__exe">{p.exe}</span>
            </div>
            <TargetSwitch onChange={(target) => onAdd(p, target)} />
          </li>
        ))}
      </ul>
    </Sheet>
  );
}
