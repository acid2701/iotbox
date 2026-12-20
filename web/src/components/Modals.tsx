import React, { useEffect, useRef, useState } from 'react';
import { CatalogComponent, CatalogPin, KanvasProject } from '../types';
import { ComponentDetailPreview, pinFill } from './ComponentArt';
import {
  CheckIcon,
  CloseIcon,
  CopyIcon,
  DownloadIcon,
  PlusIcon,
  ShareIcon,
  TrashIcon,
  UploadIcon,
} from './Icons';

interface ProjectsModalProps {
  open: boolean;
  projects: KanvasProject[];
  activeId: string;
  onClose: () => void;
  onSelect: (project: KanvasProject) => void;
  onCreateStarter: () => void;
  onCreateBlank: () => void;
  onDelete: (id: string) => void;
  onExport: () => void;
  onShare: () => void;
  onImportFile: (file: File) => void;
}

export const ProjectsModal: React.FC<ProjectsModalProps> = ({
  open,
  projects,
  activeId,
  onClose,
  onSelect,
  onCreateStarter,
  onCreateBlank,
  onDelete,
  onExport,
  onShare,
  onImportFile,
}) => {
  const fileRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="modal-proj-title" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <h2 id="modal-proj-title">Proyek Tersimpan di Browser</h2>
            <p className="modal-sub">Tersimpan otomatis di IndexedDB dan dapat diekspor sebagai berkas .kanvas.json.</p>
          </div>
          <button type="button" className="mini-btn icon-btn" onClick={onClose} aria-label="Tutup jendela proyek">
            <CloseIcon size={15} />
          </button>
        </div>

        <div className="modal-actions">
          <button type="button" className="btn-primary" onClick={onCreateStarter}>
            <PlusIcon size={14} />
            <span>Contoh Blink UNO</span>
          </button>
          <button type="button" className="btn-secondary" onClick={onCreateBlank}>
            <PlusIcon size={14} />
            <span>Proyek Kosong</span>
          </button>
          <button type="button" className="btn-secondary" onClick={onExport}>
            <DownloadIcon size={14} />
            <span>Ekspor .kanvas.json</span>
          </button>
          <button type="button" className="btn-secondary" onClick={onShare}>
            <ShareIcon size={14} />
            <span>Bagikan Link</span>
          </button>
          <button type="button" className="btn-secondary" onClick={() => fileRef.current?.click()}>
            <UploadIcon size={14} />
            <span>Impor File</span>
          </button>
          <input
            ref={fileRef}
            type="file"
            accept=".json,.kanvas.json,application/json"
            style={{ display: 'none' }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) onImportFile(f);
              e.target.value = '';
            }}
          />
        </div>

        <div className="project-list">
          {projects.length === 0 ? (
            <p className="empty-hint">Belum ada proyek lokal tersimpan.</p>
          ) : (
            projects.map((p) => (
              <div key={p.id} className={`project-row ${p.id === activeId ? 'is-active' : ''}`}>
                <button
                  type="button"
                  className="project-row-main"
                  onClick={() => {
                    onSelect(p);
                    onClose();
                  }}
                >
                  <span className="project-row-title">{p.title}</span>
                  <span className="project-row-meta">
                    {p.board} · {p.circuit.components.length} komponen · {p.circuit.wires.length} kabel
                  </span>
                </button>
                {projects.length > 1 && (
                  <button
                    type="button"
                    className="mini-btn is-danger icon-btn"
                    title={`Hapus proyek ${p.title}`}
                    aria-label={`Hapus proyek ${p.title}`}
                    onClick={() => onDelete(p.id)}
                  >
                    <TrashIcon size={14} />
                  </button>
                )}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
};

interface ShareModalProps {
  open: boolean;
  shareUrl: string | null;
  busy: boolean;
  error: string | null;
  hasEditToken: boolean;
  onClose: () => void;
  onClearError?: () => void;
  onPublish: () => void;
  onUpdateExisting: () => void;
}

export const ShareModal: React.FC<ShareModalProps> = ({
  open,
  shareUrl,
  busy,
  error,
  hasEditToken,
  onClose,
  onClearError,
  onPublish,
  onUpdateExisting,
}) => {
  const [copied, setCopied] = React.useState(false);

  useEffect(() => {
    if (!open) return;
    setCopied(false);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const fullUrl = shareUrl ? `${window.location.origin}${shareUrl}` : '';

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="modal-share-title" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <h2 id="modal-share-title">Bagikan Proyek ke Publik</h2>
            <p className="modal-sub">Snapshot rangkaian dan kode .ino disimpan di server agar bisa dibuka dan disalin (Fork) lewat tautan.</p>
          </div>
          <button type="button" className="mini-btn icon-btn" onClick={onClose} aria-label="Tutup jendela bagikan">
            <CloseIcon size={15} />
          </button>
        </div>

        {error && (
          <div className="status-banner is-error" role="alert">
            <span>{error}</span>
            {onClearError && (
              <button
                type="button"
                className="banner-close-btn"
                aria-label="Tutup pesan error berbagi"
                title="Tutup pesan error"
                onClick={onClearError}
              >
                <CloseIcon size={13} />
              </button>
            )}
          </div>
        )}

        {fullUrl ? (
          <div className="share-result">
            <label htmlFor="share-link-input" className="field-label">Tautan Publik Proyek</label>
            <div className="share-link-row">
              <input id="share-link-input" type="text" readOnly value={fullUrl} className="text-input" />
              <button
                type="button"
                className="btn-primary"
                onClick={() => {
                  navigator.clipboard?.writeText(fullUrl);
                  setCopied(true);
                }}
              >
                {copied ? <CheckIcon size={15} /> : <CopyIcon size={15} />}
                <span>{copied ? 'Tersalin' : 'Salin Link'}</span>
              </button>
            </div>
            <div className="modal-actions">
              {hasEditToken && (
                <button type="button" className="btn-secondary" disabled={busy} onClick={onUpdateExisting}>
                  {busy ? 'Memperbarui...' : 'Perbarui Link Ini'}
                </button>
              )}
              <button type="button" className="btn-secondary" disabled={busy} onClick={onPublish}>
                {busy ? 'Menyimpan...' : 'Buat Link Baru'}
              </button>
            </div>
          </div>
        ) : (
          <div className="modal-actions">
            <button type="button" className="btn-primary" disabled={busy} onClick={onPublish}>
              {busy ? 'Membuat tautan...' : 'Buat Tautan Publik Sekarang'}
            </button>
          </div>
        )}
      </div>
    </div>
  );
};

const CATEGORY_NAMES: Record<CatalogComponent['category'], string> = {
  board: 'Papan Mikrokontroler',
  basic: 'Komponen Dasar',
  output: 'Aktuator & Layar',
  sensor: 'Sensor & Input',
};

interface ComponentDetailModalProps {
  spec: CatalogComponent | null;
  readOnly: boolean;
  onClose: () => void;
  onAdd: (typeId: string) => void;
}

export const ComponentDetailModal: React.FC<ComponentDetailModalProps> = ({
  spec,
  readOnly,
  onClose,
  onAdd,
}) => {
  const [selectedPin, setSelectedPin] = useState<CatalogPin | null>(null);

  useEffect(() => {
    setSelectedPin(null);
    if (!spec) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [spec, onClose]);

  if (!spec) return null;

  const isBreadboard = spec.id === 'BREADBOARD';

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="modal-comp-detail-title"
      onClick={onClose}
    >
      <div className="modal-card modal-card-detail" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <div className="detail-title-row">
              <h2 id="modal-comp-detail-title">{spec.name.id}</h2>
              <span className="comp-badge">{spec.id}</span>
            </div>
            <p className="modal-sub">
              {CATEGORY_NAMES[spec.category]} · {spec.subtitle.id} · {spec.pinCount} pin
            </p>
          </div>
          <button
            type="button"
            className="mini-btn icon-btn"
            onClick={onClose}
            aria-label="Tutup detail komponen"
          >
            <CloseIcon size={15} />
          </button>
        </div>

        <div className="comp-detail-stage">
          <ComponentDetailPreview
            spec={spec}
            activePin={selectedPin?.name ?? null}
            onSelectPin={setSelectedPin}
          />
          {selectedPin && (
            <div className="detail-pin-callout">
              <span className="pin-dot" style={{ background: pinFill(selectedPin.kind) }} />
              <span>
                Pin <strong>{selectedPin.label || selectedPin.name}</strong> ({selectedPin.kind})
              </span>
            </div>
          )}
        </div>

        <div className="detail-pins-section">
          <div className="field-label">Daftar Pin ({spec.pinCount})</div>
          {isBreadboard ? (
            <p className="modal-sub">
              830 titik koneksi breadboard (jalur daya +/- atas &amp; bawah serta kolom terminal).
            </p>
          ) : spec.pins.length === 0 ? (
            <p className="modal-sub">Elemen catatan teks kanvas tanpa koneksi pin.</p>
          ) : (
            <div className="detail-pin-list">
              {spec.pins.map((pin) => {
                const isSelected = selectedPin?.name === pin.name;
                return (
                  <button
                    key={pin.name}
                    type="button"
                    className={`detail-pin-chip ${isSelected ? 'is-active' : ''}`}
                    onClick={() => setSelectedPin(pin)}
                  >
                    <span className="pin-dot" style={{ background: pinFill(pin.kind) }} />
                    <span className="mono-num">{pin.label || pin.name}</span>
                    <span className="pin-kind-tag">{pin.kind}</span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div className="modal-actions modal-actions-end">
          <button type="button" className="btn-secondary" onClick={onClose}>
            Tutup
          </button>
          {!readOnly && (
            <button
              type="button"
              className="btn-primary"
              onClick={() => {
                onAdd(spec.id);
                onClose();
              }}
            >
              <PlusIcon size={15} />
              <span>Tambah ke Kanvas</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
};

interface KeysModalProps {
  open: boolean;
  onClose: () => void;
}

const SHORTCUTS: Array<[string, string]> = [
  ['Space', 'Jalankan / hentikan simulasi'],
  ['Ctrl + Enter', 'Compile sketch.ino'],
  ['A', 'Buka / tutup katalog komponen (desktop)'],
  ['Ctrl + Z', 'Undo perubahan kanvas (di luar editor kode)'],
  ['Ctrl + Y', 'Redo perubahan kanvas'],
  ['R', 'Putar komponen terpilih 90°'],
  ['Delete', 'Hapus komponen / kabel terpilih'],
  ['Escape', 'Batalkan kabel aktif atau tutup dialog'],
];

export const KeysModal: React.FC<KeysModalProps> = ({ open, onClose }) => {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Pintasan keyboard" onClick={onClose}>
      <div className="modal-card modal-card-narrow" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <h2>Pintasan Keyboard</h2>
          <button type="button" className="mini-btn icon-btn" onClick={onClose} aria-label="Tutup dialog pintasan">
            <CloseIcon size={15} />
          </button>
        </div>
        <div className="keys-table">
          {SHORTCUTS.map(([combo, desc]) => (
            <div key={combo} className="keys-row">
              <kbd className="kbd-chip mono-num">{combo}</kbd>
              <span>{desc}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
