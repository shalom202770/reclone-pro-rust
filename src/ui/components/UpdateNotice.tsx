import React from 'react';
import { Download } from 'lucide-react';
import { useTranslation } from '../../i18n/context';

/** A small card that stays until it is answered: a new version is out. The download itself is in Settings. */
export const UpdateNotice = ({ version, onShow, onClose }: { version: string; onShow: () => void; onClose: () => void }) => {
  const { t } = useTranslation();
  return (
    <div role="status" aria-live="polite" className="fixed bottom-14 end-4 z-[100] flex items-center gap-3 rounded-lg border border-white/[0.12] bg-pop px-3.5 py-2.5 text-[13px] text-zinc-100 shadow-[0_8px_28px_rgba(0,0,0,0.3)]">
      <Download size={16} strokeWidth={1.5} className="shrink-0 text-sky-400" />
      <span>{t('uiSettings.updateFound', { version })}</span>
      <button onClick={onShow} className="rounded-md bg-sky-500/90 px-3 py-1 text-[12.5px] text-onaccent transition-colors hover:bg-sky-500">{t('uiSettings.updateShow')}</button>
      <button onClick={onClose} className="rounded-md px-2 py-1 text-[12.5px] text-zinc-400 transition-colors hover:bg-white/[0.06] hover:text-zinc-100">{t('uiSettings.updateLater')}</button>
    </div>
  );
};
