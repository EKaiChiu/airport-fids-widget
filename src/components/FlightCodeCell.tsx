import { useEffect, useMemo, useState } from 'react';
import { AllianceLogoStyle } from '../types/flight';
import starAllianceIcon from '../assets/alliances/star-alliance.svg';
import skyTeamIcon from '../assets/alliances/skyteam.svg';
import oneworldIcon from '../assets/alliances/oneworld.svg';

type AllianceKey = 'star' | 'skyteam' | 'oneworld' | null;
type NonNullAlliance = Exclude<AllianceKey, null>;
type IconAnimKind = 'none' | 'enter' | 'exit' | 'crossfade';

const ALLIANCE_ASSETS: Record<NonNullAlliance, { src: string; alt: string }> = {
  star: { src: starAllianceIcon, alt: 'Star Alliance' },
  skyteam: { src: skyTeamIcon, alt: 'SkyTeam' },
  oneworld: { src: oneworldIcon, alt: 'oneworld' },
};

const STAR_ALLIANCE_CODES = new Set([
  'CA', 'ZH', 'SQ', 'NH', 'LH', 'UA', 'AC', 'TG', 'BR', 'OZ', 'TK', 'LX', 'OS',
  'ET', 'NZ', 'SK', 'TP', 'LO', 'MS', 'AI', 'AV', 'CM', 'SN', 'A3', 'OU', 'SA',
]);

// Note: CZ (China Southern) left SkyTeam and MUST NOT show a SkyTeam icon.
const SKYTEAM_CODES = new Set([
  'MU', 'FM', 'MF', 'CI', 'KE', 'AF', 'KL', 'DL', 'VN', 'GA', 'SV', 'AM', 'AR',
  'UX', 'KQ', 'ME', 'RO', 'VS',
]);

const ONEWORLD_CODES = new Set([
  'CX', 'JL', 'BA', 'AA', 'QF', 'QR', 'MH', 'AY', 'IB', 'UL', 'AS', 'AT', 'FJ',
  'RJ', 'WY',
]);

const ICON_TRANSITION_CLEANUP_MS = 440;

function extractAirlineCode(flightNo: string): string {
  const clean = flightNo.trim().toUpperCase();
  const match = clean.match(/^([A-Z0-9]{2})(?:\s|\d|$)/);
  return match ? match[1] : '';
}

function getAllianceForFlight(flightNo: string): AllianceKey {
  const code = extractAirlineCode(flightNo);
  if (!code) return null;
  if (STAR_ALLIANCE_CODES.has(code)) return 'star';
  if (SKYTEAM_CODES.has(code)) return 'skyteam';
  if (ONEWORLD_CODES.has(code)) return 'oneworld';
  return null;
}

function AllianceIconSlot({
  alliance,
  mono,
}: {
  alliance: AllianceKey;
  mono: boolean;
}) {
  const [slot, setSlot] = useState<{
    curr: AllianceKey;
    prev: AllianceKey;
    anim: IconAnimKind;
    seq: number;
  }>({
    curr: alliance,
    prev: null,
    anim: 'none',
    seq: 0,
  });

  useEffect(() => {
    setSlot((s) => {
      if (s.curr === alliance) return s;

      let anim: IconAnimKind = 'none';
      if (s.curr !== null && alliance === null) {
        anim = 'exit';
      } else if (s.curr === null && alliance !== null) {
        anim = 'enter';
      } else if (s.curr !== null && alliance !== null) {
        anim = 'crossfade';
      }

      return {
        curr: alliance,
        prev: s.curr,
        anim,
        seq: s.seq + 1,
      };
    });
  }, [alliance]);

  useEffect(() => {
    if (slot.anim === 'none') return;
    const t = window.setTimeout(() => {
      setSlot((s) => (s.seq === slot.seq ? { ...s, prev: null, anim: 'none' } : s));
    }, ICON_TRANSITION_CLEANUP_MS);
    return () => window.clearTimeout(t);
  }, [slot.anim, slot.seq]);

  const exitClass =
    slot.anim === 'exit'
      ? 'is-icon-exit'
      : slot.anim === 'crossfade'
        ? 'is-icon-cross-out'
        : '';

  const enterClass =
    slot.anim === 'enter'
      ? 'is-icon-enter'
      : slot.anim === 'crossfade'
        ? 'is-icon-cross-in'
        : '';

  const imgClass = mono ? 'alliance-img is-mono' : 'alliance-img';

  return (
    <span className="alliance-slot" aria-hidden="true">
      {slot.prev !== null && (
        <span
          key={`prev-${slot.prev}-${slot.seq}`}
          className={`alliance-layer ${exitClass}`}
        >
          <img
            className={imgClass}
            src={ALLIANCE_ASSETS[slot.prev].src}
            alt={ALLIANCE_ASSETS[slot.prev].alt}
            width={15}
            height={15}
            draggable={false}
          />
        </span>
      )}
      {slot.curr !== null && (
        <span
          key={`curr-${slot.curr}`}
          className={`alliance-layer ${enterClass}`}
        >
          <img
            className={imgClass}
            src={ALLIANCE_ASSETS[slot.curr].src}
            alt={ALLIANCE_ASSETS[slot.curr].alt}
            width={15}
            height={15}
            draggable={false}
          />
        </span>
      )}
    </span>
  );
}

interface FlightCodeCellProps {
  flightNo: string;
  flightNos?: string[];
  intervalSec?: number;
  logoStyle?: AllianceLogoStyle;
  paused?: boolean;
}

/**
 * FLIGHT column cell with decoupled stationary alliance icon slot (official/mono/hidden)
 * and micro-distance (±16px) cross-sliding codeshare text viewport (0s disables rotation).
 */
export function FlightCodeCell({
  flightNo,
  flightNos,
  intervalSec = 4,
  logoStyle = 'official',
  paused = false,
}: FlightCodeCellProps) {
  const codes = useMemo(() => {
    const raw = flightNos && flightNos.length > 0 ? flightNos : [flightNo];
    const seen = new Set<string>();
    const out: string[] = [];
    for (const c of raw) {
      const trimmed = c.trim();
      const key = trimmed.replace(/\s+/g, '').toUpperCase();
      if (!key || seen.has(key)) continue;
      seen.add(key);
      out.push(trimmed);
      if (out.length >= 5) break;
    }
    return out.length > 0 ? out : [flightNo];
  }, [flightNo, flightNos]);

  const [slide, setSlide] = useState<{ curr: number; prev: number | null; tick: number }>({
    curr: 0,
    prev: null,
    tick: 0,
  });

  const rotationEnabled = intervalSec > 0 && codes.length > 1;
  const codesKey = codes.join('|');

  useEffect(() => {
    setSlide({ curr: 0, prev: null, tick: 0 });
  }, [codesKey]);

  useEffect(() => {
    if (!rotationEnabled || paused) return;

    const ms = Math.max(2, Math.min(15, intervalSec)) * 1000;
    const timer = window.setInterval(() => {
      setSlide((s) => ({
        prev: s.curr % codes.length,
        curr: (s.curr + 1) % codes.length,
        tick: s.tick + 1,
      }));
    }, ms);

    return () => window.clearInterval(timer);
  }, [codes.length, codesKey, intervalSec, paused, rotationEnabled]);

  const currCode = rotationEnabled ? codes[slide.curr % codes.length] : codes[0];
  const prevCode =
    rotationEnabled && slide.prev !== null ? codes[slide.prev % codes.length] : null;
  const currAlliance = getAllianceForFlight(currCode);

  return (
    <span className="flight-cell-layout">
      {logoStyle !== 'hidden' && (
        <AllianceIconSlot alliance={currAlliance} mono={logoStyle === 'mono'} />
      )}
      <span className="flight-text-viewport">
        {!rotationEnabled ? (
          <span className="flight-text-static">{currCode}</span>
        ) : (
          <>
            {slide.tick > 0 && prevCode !== null && (
              <span key={`out-${slide.tick}`} className="flight-text-item is-slide-out">
                {prevCode}
              </span>
            )}
            <span
              key={`in-${slide.tick}`}
              className={`flight-text-item ${slide.tick > 0 ? 'is-slide-in' : ''}`}
            >
              {currCode}
            </span>
          </>
        )}
      </span>
    </span>
  );
}
