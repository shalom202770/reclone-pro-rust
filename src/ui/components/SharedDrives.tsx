import React, { useEffect, useState } from 'react';
import { Check, Loader2 } from 'lucide-react';
import { useTranslation } from '../../i18n/context';
import { backend } from '../lib/backend';

const WITH_ME = 'shared-with-me';

interface SharedDrivesProps {
  remote: string;
  onAdded: () => void;
  onToast: (message: string, kind?: 'ok' | 'error') => void;
}

/** What is shared in one Google account: "Shared with me" and the shared drives. Each is added to the sidebar as its own account. */
export const SharedDrives = ({ remote, onAdded, onToast }: SharedDrivesProps) => {
  const { t } = useTranslation();
  const [drives, setDrives] = useState<Array<{ id: string; name: string }> | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState('');
  const [added, setAdded] = useState<Set<string>>(new Set());

  useEffect(() => {
    let alive = true;
    backend.listSharedDrives!(remote)
      .then((list) => { if (alive) setDrives(list); })
      .catch((e) => { if (alive) setError(String(e?.message ?? e)); });
    return () => { alive = false; };
  }, [remote]);

  const add = async (id: string, run: () => Promise<string>) => {
    setBusy(id);
    try {
      const name = await run();
      setAdded((s) => new Set(s).add(id));
      onToast(t('uiSettings.sharedDrivesAdded', { name }));
      onAdded();
    } catch { onToast(t('uiSettings.sharedDrivesFailed'), 'error'); }
    finally { setBusy(''); }
  };

  const row = (id: string, label: string, run: () => Promise<string>) => (
    <div key={id} className="flex items-center gap-3 py-1">
      <span dir="auto" className="min-w-0 flex-1 truncate text-start text-zinc-200">{label}</span>
      {added.has(id) ? <Check size={15} strokeWidth={1.5} className="text-emerald-400" /> : (
        <button onClick={() => add(id, run)} disabled={!!busy} aria-label={`${t('uiSettings.sharedDrivesAdd')} ${label}`} className="flex items-center gap-1.5 rounded-md border border-white/10 px-2.5 py-0.5 text-[12px] text-zinc-200 hover:bg-white/[0.06] disabled:opacity-40">
          {busy === id && <Loader2 size={12} className="animate-spin" />}{t('uiSettings.sharedDrivesAdd')}
        </button>
      )}
    </div>
  );

  return (
    <div className="border-b border-white/[0.05] bg-white/[0.025] px-3 py-2.5 text-[12.5px]">
      <div className="mb-2 text-[11.5px] leading-relaxed text-zinc-500">{t('uiSettings.sharedHint')}</div>
      {row(WITH_ME, t('uiSettings.sharedWithMe'), () => backend.addSharedWithMe!(remote))}
      <div className="mb-2 text-[11.5px] leading-relaxed text-zinc-500">{t('uiSettings.sharedWithMeHint')}</div>
      <div className="mb-1 mt-3 text-[11.5px] font-medium text-zinc-400">{t('uiSettings.sharedDrives')}</div>
      {error ? (
        <div className="text-red-300">
          {t('uiSettings.sharedDrivesFailed')}
          <div dir="auto" className="mt-1 line-clamp-3 break-words text-[11.5px] text-zinc-500">{error}</div>
        </div>
      ) : !drives ? (
        <div className="flex items-center gap-2 text-zinc-400"><Loader2 size={13} className="animate-spin" /> {t('uiSettings.sharedDrivesLoading')}</div>
      ) : drives.length === 0 ? (
        <div className="leading-relaxed text-zinc-400">{t('uiSettings.sharedDrivesNone')}</div>
      ) : drives.map((d) => row(d.id, d.name, () => backend.addSharedDrive!(remote, d.id, d.name)))}
    </div>
  );
};
