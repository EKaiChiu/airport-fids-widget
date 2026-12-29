import { DisplayLang } from '../types/flight';

interface FlipTextProps {
  zh: string;
  en: string;
  lang: DisplayLang;
  rowIndex?: number;
  className?: string;
}

/**
 * 3D Vertical Slot-Flip bilingual text cell.
 * Fixed height mask + dual stacked layers ensure zero layout jitter during cascade flips.
 */
export function FlipText({ zh, en, lang, rowIndex = 0, className = '' }: FlipTextProps) {
  const isZh = lang === 'zh';

  return (
    <span
      className={`slot-flip ${className}`}
      style={{ '--row-index': rowIndex } as React.CSSProperties}
    >
      <span className={`slot-layer ${isZh ? 'is-active' : 'is-exit-up'}`}>
        {zh}
      </span>
      <span className={`slot-layer ${!isZh ? 'is-active' : 'is-enter-down'}`}>
        {en}
      </span>
    </span>
  );
}
