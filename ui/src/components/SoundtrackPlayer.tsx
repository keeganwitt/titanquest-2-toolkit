import { useEffect, useMemo, useRef, useState } from "react";
import {
  exportSoundtrackTrack,
  getSoundtrackAudio,
  pickSaveOggPath,
} from "../api";
import type { SoundtrackTrack } from "../types";

interface Props {
  tracks: SoundtrackTrack[];
  onNotify: (msg: string) => void;
  onError: (err: string) => void;
}

function fmtSec(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return "0:00";
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

export function SoundtrackPlayer({ tracks, onNotify, onError }: Props) {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const objectUrlRef = useRef<string | null>(null);
  const playRequestRef = useRef(0);
  const [currentTrack, setCurrentTrack] = useState<SoundtrackTrack | null>(null);
  const [loadingTrack, setLoadingTrack] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [shuffle, setShuffle] = useState(false);
  const [repeat, setRepeat] = useState(false);
  const [volume, setVolume] = useState(0.65);
  const [muted, setMuted] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const [chapter, setChapter] = useState("All");

  const chapters = useMemo(() => {
    const s = new Set(tracks.map((t) => t.chapter));
    return ["All", ...Array.from(s).sort()];
  }, [tracks]);

  const filteredTracks = useMemo(() => {
    const q = filter.trim().toLowerCase();
    return tracks.filter((t) => {
      if (chapter !== "All" && t.chapter !== chapter) return false;
      if (!q) return true;
      return (
        t.title.toLowerCase().includes(q) ||
        t.chapter.toLowerCase().includes(q) ||
        t.raw_name.toLowerCase().includes(q)
      );
    });
  }, [tracks, chapter, filter]);

  useEffect(() => {
    if (audioRef.current) {
      audioRef.current.volume = volume;
      audioRef.current.muted = muted;
    }
  }, [volume, muted]);

  useEffect(() => {
    return () => {
      if (objectUrlRef.current) {
        URL.revokeObjectURL(objectUrlRef.current);
        objectUrlRef.current = null;
      }
    };
  }, []);

  const playTrack = async (track: SoundtrackTrack) => {
    const reqId = ++playRequestRef.current;
    setLoadingTrack(true);
    setCurrentTrack(track);
    try {
      const bytes = await getSoundtrackAudio(track.index);
      if (reqId !== playRequestRef.current) return;
      const blob = new Blob([bytes], { type: "audio/ogg" });
      const nextUrl = URL.createObjectURL(blob);
      if (objectUrlRef.current) {
        URL.revokeObjectURL(objectUrlRef.current);
      }
      objectUrlRef.current = nextUrl;
      setCurrentTime(0);
      setDuration(track.duration_seconds);
      const el = audioRef.current;
      if (el) {
        el.src = nextUrl;
        el.volume = volume;
        el.muted = muted;
        el.currentTime = 0;
        el.load();
        await el.play();
      }
    } catch (e) {
      if (reqId === playRequestRef.current) {
        setPlaying(false);
        onError(String(e));
      }
    } finally {
      if (reqId === playRequestRef.current) {
        setLoadingTrack(false);
      }
    }
  };

  const handleTogglePlay = async () => {
    if (!currentTrack) {
      const main =
        tracks.find((t) => t.raw_name.includes("maintheme_menu")) ?? tracks[0];
      if (main) await playTrack(main);
      return;
    }
    const el = audioRef.current;
    if (!el) return;
    if (playing) {
      el.pause();
    } else {
      try {
        await el.play();
      } catch (e) {
        onError(String(e));
      }
    }
  };

  const stepTrack = (delta: number) => {
    if (tracks.length === 0) return;
    if (shuffle) {
      const rand = tracks[Math.floor(Math.random() * tracks.length)];
      void playTrack(rand);
      return;
    }
    const curIdx = currentTrack
      ? tracks.findIndex((t) => t.index === currentTrack.index)
      : -1;
    const nextIdx = (curIdx + delta + tracks.length) % tracks.length;
    void playTrack(tracks[nextIdx]);
  };

  const handleExport = async () => {
    if (!currentTrack) return;
    try {
      const dest = await pickSaveOggPath(currentTrack.raw_name);
      if (!dest) return;
      const bytes = await exportSoundtrackTrack(currentTrack.index, dest);
      onNotify(
        `Exported '${currentTrack.title}' (${Math.round(bytes / 1024)} KB) to ${dest}`
      );
    } catch (e) {
      onError(String(e));
    }
  };

  if (tracks.length === 0) {
    return null;
  }

  return (
    <div className="soundtrack-wrapper">
      {drawerOpen && (
        <div className="soundtrack-drawer">
          <div className="soundtrack-drawer-head">
            <strong style={{ fontFamily: "var(--font-display)", color: "var(--gold-bright)" }}>
              Titan Quest II Soundtrack ({tracks.length} tracks from music.bank)
            </strong>
            <div style={{ display: "flex", gap: 8 }}>
              <select value={chapter} onChange={(e) => setChapter(e.target.value)}>
                {chapters.map((c) => (
                  <option key={c} value={c}>
                    {c}
                  </option>
                ))}
              </select>
              <input
                type="search"
                placeholder="Search tracks…"
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
              />
              <button onClick={() => setDrawerOpen(false)}>Close</button>
            </div>
          </div>
          <div className="soundtrack-track-list">
            {filteredTracks.map((t) => {
              const active = currentTrack?.index === t.index;
              return (
                <button
                  key={t.index}
                  className={`track-row ${active ? "active" : ""}`}
                  onClick={() => void playTrack(t)}
                >
                  <span className="track-row-title">{t.title}</span>
                  <span className="track-row-meta">
                    {t.chapter} · {fmtSec(t.duration_seconds)}
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      )}

      <footer className="soundtrack-bar">
        <audio
          ref={audioRef}
          loop={repeat}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onTimeUpdate={(e) => setCurrentTime(e.currentTarget.currentTime)}
          onLoadedMetadata={(e) => setDuration(e.currentTarget.duration)}
          onError={() => {
            setPlaying(false);
            onError("Failed to decode soundtrack audio in player");
          }}
          onEnded={() => {
            setPlaying(false);
            if (!repeat) stepTrack(1);
          }}
        />

        <div className="st-controls">
          <button onClick={() => stepTrack(-1)} title="Previous track">
            ⏮
          </button>
          <button
            className="primary"
            disabled={loadingTrack}
            onClick={() => void handleTogglePlay()}
          >
            {loadingTrack ? "…" : playing ? "⏸" : "▶"}
          </button>
          <button onClick={() => stepTrack(1)} title="Next track">
            ⏭
          </button>
          <button
            className={shuffle ? "secondary" : ""}
            onClick={() => setShuffle(!shuffle)}
            title="Shuffle"
          >
            ⇄
          </button>
          <button
            className={repeat ? "secondary" : ""}
            onClick={() => setRepeat(!repeat)}
            title="Repeat track"
          >
            ↻
          </button>
        </div>

        <div className="st-now">
          <div className="st-track-title">
            {currentTrack
              ? `${currentTrack.title} · ${currentTrack.chapter}`
              : "Titan Quest II Soundtrack — Click Play or open Tracks"}
          </div>
          <div className="st-scrub">
            <span>{fmtSec(currentTime)}</span>
            <input
              type="range"
              min={0}
              max={Math.max(1, duration)}
              step={0.5}
              value={currentTime}
              onChange={(e) => {
                const v = Number(e.target.value);
                setCurrentTime(v);
                if (audioRef.current) audioRef.current.currentTime = v;
              }}
            />
            <span>{fmtSec(duration)}</span>
          </div>
        </div>

        <div className="st-right">
          <button
            type="button"
            className={muted || volume === 0 ? "secondary" : ""}
            onClick={() => setMuted((m) => !m)}
            title={muted || volume === 0 ? "Unmute" : "Mute"}
            aria-label={muted || volume === 0 ? "Unmute" : "Mute"}
            style={{ padding: "4px 8px" }}
          >
            {muted || volume === 0 ? "🔇" : volume < 0.5 ? "🔉" : "🔊"}
          </button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={muted ? 0 : volume}
            onChange={(e) => {
              const next = Number(e.target.value);
              setVolume(next);
              if (next > 0 && muted) setMuted(false);
            }}
            title={muted ? "Muted" : `Volume ${Math.round(volume * 100)}%`}
            style={{ width: 84 }}
          />
          {currentTrack && (
            <button onClick={() => void handleExport()} title="Export current track as .ogg">
              Export .ogg
            </button>
          )}
          <button
            className={drawerOpen ? "secondary" : ""}
            onClick={() => setDrawerOpen(!drawerOpen)}
          >
            Tracks ({tracks.length})
          </button>
        </div>
      </footer>
    </div>
  );
}
