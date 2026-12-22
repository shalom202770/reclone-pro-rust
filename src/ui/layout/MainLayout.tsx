import React, { ReactNode, useEffect, useState } from 'react';
import { useTranslation } from '../../i18n/context';
import { backend } from '../lib/backend';

export const MainLayout = ({ sidebar, toolbar, bottom, children }: { sidebar: ReactNode, toolbar: ReactNode, bottom?: ReactNode, children: ReactNode }) => {
  const { isRtl } = useTranslation();
  /** where the system put the window buttons; undefined / null = not known, so room is kept for them */
  const [side, setSide] = useState<Awaited<ReturnType<typeof backend.windowButtonsSide>>>(null);
  useEffect(() => { backend.windowButtonsSide().then(setSide).catch(() => {}); }, []);
  const barEnd = isRtl ? 'left' : 'right';
  return (
    <div className="flex h-screen w-screen overflow-hidden bg-transparent text-white">
      {/* pt-10 keeps the macOS window buttons clear of the first section title when they sit over the sidebar;
          pe-20 on the top bar keeps them clear of its buttons, only when they really sit at the bar's far end (that
          depends on the app language and, separately, on the language of macOS itself) */}
      <div className="h-full w-60 shrink-0 border-e border-white/[0.08] rc-bg-side backdrop-blur-xl pt-10">
        {sidebar}
      </div>
      <div className="flex h-full min-w-0 flex-1 flex-col">
        <div data-testid="top-bar" className={`h-14 shrink-0 border-b border-white/[0.08] rc-bg-bar backdrop-blur-md mac-drag-region ${!side || side === barEnd ? 'pe-20' : ''}`}>{toolbar}</div>
        <div className="flex min-h-0 flex-1 flex-row overflow-hidden">{children}</div>
        {bottom}
      </div>
    </div>
  );
};
export default MainLayout;
