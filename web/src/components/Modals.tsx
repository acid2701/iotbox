import React, { useEffect, useRef, useState } from 'react';
import { CatalogComponent, CatalogPin, KanvasProject, ProjectSummary, ProjectVisibility } from '../types';
import { ComponentDetailPreview, pinFill } from './ComponentArt';
import {
  ArchiveZipIcon,
  CheckIcon,
  CloseIcon,
  CopyIcon,
  DownloadIcon,
  FeedGridIcon,
  FileDocIcon,
  ImageIcon,
  PlusIcon,
  PrinterIcon,
  ShareIcon,
  TrashIcon,
  UploadIcon,
  UsbIcon,
  UsersGroupIcon,
} from './Icons';
import { BomItem } from '../exportUtils';

interface ProjectsModalProps {
  open: boolean;
  projects: KanvasProject[];
  activeId: string;
  cloudAccountProjects: ProjectSummary[];
  cloudGuestProjects: ProjectSummary[];
  cloudLoading: boolean;
  cloudError: string | null;
  signedIn: boolean;
  onClose: () => void;
  onSelect: (project: KanvasProject) => void;
  onCreateStarter: () => void;
  onCreateBlank: () => void;
  onDelete: (id: string) => void;
  onExport: () => void;
  onOpenExportHub: () => void;
  onShare: () => void;
  onImportFile: (file: File) => void;
  onOpenCloudSlug: (slug: string) => void;
  onNavigate?: (path: string) => void;
  onChangeCloudVisibility: (slug: string, vis: ProjectVisibility) => void;
  onDeleteCloudProject: (slug: string) => void;
  onClaimGuestProjects: () => void;
}

const VIS_LABELS: Record<ProjectVisibility, string> = {
  private: 'Privat',
  unlisted: 'Link',
  public: 'Publik',
};

export const ProjectsModal: React.FC<ProjectsModalProps> = ({
  open,
  projects,
  activeId,
  cloudAccountProjects,
  cloudGuestProjects,
  cloudLoading,
  cloudError,
  signedIn,
  onClose,
  onSelect,
  onCreateStarter,
  onCreateBlank,
  onDelete,
  onExport,
  onOpenExportHub,
  onShare,
  onImportFile,
  onOpenCloudSlug,
  onNavigate,
  onChangeCloudVisibility,
  onDeleteCloudProject,
  onClaimGuestProjects,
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

  const renderCloudRow = (cp: ProjectSummary) => (
    <div key={cp.slug} className="project-row cloud-project-row">
      <button
        type="button"
        className="project-row-main"
        onClick={() => {
          onOpenCloudSlug(cp.slug);
          onClose();
        }}
      >
        <span className="project-row-title">{cp.title}</span>
        <span className="project-row-meta">
          /p/{cp.slug} · {cp.board} · {cp.views}x dilihat · {VIS_LABELS[cp.visibility]}
        </span>
      </button>
      <div className="cloud-row-controls">
        <select
          className="vis-select"
          aria-label={`Visibilitas ${cp.title}`}
          value={cp.visibility}
          onChange={(e) => onChangeCloudVisibility(cp.slug, e.target.value as ProjectVisibility)}
        >
          <option value="private">Privat</option>
          <option value="unlisted">Link</option>
          <option value="public">Publik</option>
        </select>
        <button
          type="button"
          className="mini-btn is-danger icon-btn"
          title={`Hapus proyek cloud ${cp.title}`}
          aria-label={`Hapus proyek cloud ${cp.title}`}
          onClick={() => onDeleteCloudProject(cp.slug)}
        >
          <TrashIcon size={14} />
        </button>
      </div>
    </div>
  );

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="modal-proj-title" onClick={onClose}>
      <div className="modal-card modal-card-wide" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <h2 id="modal-proj-title">Proyek Saya (Lokal &amp; Cloud)</h2>
            <p className="modal-sub">
              Tersimpan otomatis di IndexedDB browser ini. Proyek tamu di server dipisahkan per perangkat lewat cookie aman <code>HttpOnly</code>, jadi beda perangkat atau browser tetap punya daftar proyek berbeda walau satu Wi-Fi.
            </p>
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
          <button
            type="button"
            className="btn-secondary"
            onClick={() => {
              onClose();
              onOpenExportHub();
            }}
          >
            <ArchiveZipIcon size={14} />
            <span>Ekspor &amp; USB</span>
          </button>
          <button type="button" className="btn-secondary" onClick={onShare}>
            <ShareIcon size={14} />
            <span>Bagikan / Simpan Cloud</span>
          </button>
          <button type="button" className="btn-secondary" onClick={() => fileRef.current?.click()}>
            <UploadIcon size={14} />
            <span>Impor File</span>
          </button>
          <a
            href="/feed"
            className="btn-secondary link-btn"
            onClick={(e) => {
              if (onNavigate) {
                e.preventDefault();
                onNavigate('/feed');
              }
            }}
          >
            <FeedGridIcon size={14} />
            <span>Feed Karya</span>
          </a>
          <a
            href="/classes"
            className="btn-secondary link-btn"
            onClick={(e) => {
              if (onNavigate) {
                e.preventDefault();
                onNavigate('/classes');
              }
            }}
          >
            <UsersGroupIcon size={14} />
            <span>Kelas</span>
          </a>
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

        <div className="projects-section-head">Lokal di Browser Ini ({projects.length})</div>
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

        <div className="projects-section-head">
          <span>{signedIn ? 'Cloud Akun Saya' : 'Cloud Perangkat Ini (Tamu)'}</span>
          {signedIn && cloudGuestProjects.length > 0 && (
            <button type="button" className="mini-btn" onClick={onClaimGuestProjects}>
              Klaim {cloudGuestProjects.length} proyek perangkat ini
            </button>
          )}
        </div>
        <div className="project-list">
          {cloudLoading ? (
            <p className="empty-hint">Memuat daftar proyek cloud...</p>
          ) : cloudError ? (
            <p className="empty-hint">{cloudError}</p>
          ) : signedIn ? (
            <>
              {cloudAccountProjects.length === 0 && cloudGuestProjects.length === 0 ? (
                <p className="empty-hint">Belum ada proyek tersimpan di cloud. Gunakan tombol Bagikan / Simpan Cloud.</p>
              ) : (
                <>
                  {cloudAccountProjects.map(renderCloudRow)}
                  {cloudGuestProjects.map(renderCloudRow)}
                </>
              )}
            </>
          ) : cloudGuestProjects.length === 0 ? (
            <p className="empty-hint">Belum ada proyek cloud dari perangkat ini.</p>
          ) : (
            cloudGuestProjects.map(renderCloudRow)
          )}
        </div>
      </div>
    </div>
  );
};

interface ShareModalProps {
  open: boolean;
  shareUrl: string | null;
  visibility: ProjectVisibility;
  busy: boolean;
  error: string | null;
  hasEditToken: boolean;
  onChangeVisibility: (vis: ProjectVisibility) => void;
  onClose: () => void;
  onClearError?: () => void;
  onPublish: () => void;
  onUpdateExisting: () => void;
}

export const ShareModal: React.FC<ShareModalProps> = ({
  open,
  shareUrl,
  visibility,
  busy,
  error,
  hasEditToken,
  onChangeVisibility,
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
            <h2 id="modal-share-title">Simpan &amp; Bagikan Proyek</h2>
            <p className="modal-sub">Pilih tingkat akses proyek: privat (hanya perangkat atau akun ini), lewat link, atau publik.</p>
          </div>
          <button type="button" className="mini-btn icon-btn" onClick={onClose} aria-label="Tutup jendela bagikan">
            <CloseIcon size={15} />
          </button>
        </div>

        <div className="share-vis-row">
          <label htmlFor="share-visibility-select" className="field-label">Visibilitas Proyek</label>
          <select
            id="share-visibility-select"
            className="text-input"
            value={visibility}
            onChange={(e) => onChangeVisibility(e.target.value as ProjectVisibility)}
          >
            <option value="private">Privat (hanya akun / perangkat pembuat)</option>
            <option value="unlisted">Tidak terdaftar (bisa dibuka lewat tautan)</option>
            <option value="public">Publik (siap tampil di Feed Fase 7)</option>
          </select>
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
            <label htmlFor="share-link-input" className="field-label">Tautan Proyek</label>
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
                {busy ? 'Menyimpan...' : 'Simpan Sebagai Link Baru'}
              </button>
            </div>
          </div>
        ) : (
          <div className="modal-actions">
            <button type="button" className="btn-primary" disabled={busy} onClick={onPublish}>
              {busy ? 'Menyimpan proyek...' : 'Simpan ke Server & Buat Tautan'}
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

interface ExportModalProps {
  open: boolean;
  board: string;
  bom: BomItem[];
  wireCount: number;
  hasHex: boolean;
  customHexInfo: { name: string; bytes: number } | null;
  usbSupported: boolean;
  flashBaud: number;
  flashing: boolean;
  flashProgress: number;
  flashStatus: string | null;
  flashError: string | null;
  onClose: () => void;
  onExportJson: () => void;
  onExportMd: () => void;
  onExportPdf: () => void;
  onExportSvg: () => void;
  onExportPng: () => void;
  onExportZip: () => void;
  onLoadHexFile: (file: File) => void;
  onClearCustomHex: () => void;
  onChangeFlashBaud: (baud: number) => void;
  onFlashUsb: () => void;
}

export const ExportModal: React.FC<ExportModalProps> = ({
  open,
  board,
  bom,
  wireCount,
  hasHex,
  customHexInfo,
  usbSupported,
  flashBaud,
  flashing,
  flashProgress,
  flashStatus,
  flashError,
  onClose,
  onExportJson,
  onExportMd,
  onExportPdf,
  onExportSvg,
  onExportPng,
  onExportZip,
  onLoadHexFile,
  onClearCustomHex,
  onChangeFlashBaud,
  onFlashUsb,
}) => {
  const hexRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const totalParts = bom.reduce((sum, item) => sum + item.qty, 0);
  const isMega = board === 'arduino:avr:mega';
  const isNonAvr = !board.startsWith('arduino:avr:');

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="modal-export-title"
      onClick={onClose}
    >
      <div className="modal-card modal-card-detail" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <h2 id="modal-export-title">Ekspor, Auto-BOM &amp; Flash USB</h2>
            <p className="modal-sub">
              Unduh dokumentasi, gambar vektor/PNG, bundel ZIP, muat firmware .hex lokal, atau flash langsung lewat Web Serial API.
            </p>
          </div>
          <button type="button" className="mini-btn icon-btn" onClick={onClose} aria-label="Tutup jendela ekspor">
            <CloseIcon size={15} />
          </button>
        </div>

        <div className="export-section">
          <div className="field-label">Ekspor Proyek &amp; Dokumentasi</div>
          <div className="export-btn-grid">
            <button type="button" className="btn-secondary" onClick={onExportMd}>
              <FileDocIcon size={14} />
              <span>Markdown (.md)</span>
            </button>
            <button type="button" className="btn-secondary" onClick={onExportPdf}>
              <PrinterIcon size={14} />
              <span>Cetak / PDF</span>
            </button>
            <button type="button" className="btn-secondary" onClick={onExportSvg}>
              <ImageIcon size={14} />
              <span>Gambar .svg</span>
            </button>
            <button type="button" className="btn-secondary" onClick={onExportPng}>
              <ImageIcon size={14} />
              <span>Gambar .png</span>
            </button>
            <button type="button" className="btn-primary" onClick={onExportZip}>
              <ArchiveZipIcon size={14} />
              <span>Bundel .zip</span>
            </button>
            <button type="button" className="btn-secondary" onClick={onExportJson}>
              <DownloadIcon size={14} />
              <span>.kanvas.json</span>
            </button>
          </div>
        </div>

        <div className="export-section">
          <div className="field-label">Firmware .hex Lokal &amp; Flash USB (Web Serial)</div>
          <div className="hex-usb-row">
            <button type="button" className="btn-secondary" onClick={() => hexRef.current?.click()}>
              <UploadIcon size={14} />
              <span>Muat .hex lokal</span>
            </button>
            <input
              ref={hexRef}
              type="file"
              accept=".hex,text/plain"
              style={{ display: 'none' }}
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) onLoadHexFile(f);
                e.target.value = '';
              }}
            />
            <select
              aria-label="Baud rate bootloader USB"
              className="board-select"
              disabled={flashing}
              value={String(flashBaud)}
              onChange={(e) => onChangeFlashBaud(Number(e.target.value))}
            >
              <option value="115200">115200 (Uno / Nano baru)</option>
              <option value="57600">57600 (Nano lama)</option>
            </select>
            <button
              type="button"
              className="btn-primary"
              disabled={flashing || !usbSupported || isMega || isNonAvr}
              onClick={onFlashUsb}
            >
              <UsbIcon size={14} />
              <span>{flashing ? `Flashing ${flashProgress}%...` : 'Flash USB'}</span>
            </button>
          </div>

          {customHexInfo && (
            <div className="custom-hex-chip">
              <span className="mono-num">
                HEX aktif: <strong>{customHexInfo.name}</strong> ({customHexInfo.bytes} B)
              </span>
              <button
                type="button"
                className="bp-chip-x"
                aria-label="Hapus file .hex lokal"
                onClick={onClearCustomHex}
              >
                <CloseIcon size={12} />
              </button>
            </div>
          )}

          {!customHexInfo && !hasHex && (
            <p className="modal-sub">
              Belum ada firmware siap. Saat menekan Flash USB, sketch akan di-compile otomatis terlebih dahulu, atau muat berkas <code>.hex</code> lokal.
            </p>
          )}
          {!usbSupported && (
            <div className="status-banner is-warn" role="status">
              <span>Browser ini belum mendukung Web Serial API. Gunakan Chrome, Edge, atau Chromium desktop via HTTPS untuk flash USB.</span>
            </div>
          )}
          {isMega && (
            <div className="status-banner is-warn" role="status">
              <span>Flash USB otomatis untuk Arduino Mega (STK500v2) belum didukung; gunakan Uno atau Nano (STK500v1).</span>
            </div>
          )}
          {isNonAvr && (
            <div className="status-banner is-warn" role="status">
              <span>Flash USB otomatis hanya untuk Arduino AVR (STK500v1). Untuk board ini, unduh berkas firmware (<code>.bin</code> / <code>.uf2</code>) lalu flash secara manual.</span>
            </div>
          )}
          {flashing && (
            <div className="flash-progress-wrap" aria-live="polite">
              <div className="flash-progress-track">
                <div className="flash-progress-bar" style={{ width: `${flashProgress}%` }} />
              </div>
              <span className="modal-sub mono-num">{flashStatus}</span>
            </div>
          )}
          {!flashing && flashStatus && !flashError && (
            <div className="status-banner is-ok" role="status">
              <span>{flashStatus}</span>
            </div>
          )}
          {flashError && (
            <div className="status-banner is-error" role="alert">
              <span>{flashError}</span>
            </div>
          )}
        </div>

        <div className="export-section">
          <div className="field-label">
            Auto-BOM ({totalParts} komponen · {wireCount} kabel)
          </div>
          {bom.length === 0 ? (
            <p className="empty-hint">Belum ada komponen di kanvas.</p>
          ) : (
            <div className="bom-table-wrap">
              <table className="bom-table">
                <thead>
                  <tr>
                    <th>Komponen</th>
                    <th>Kode</th>
                    <th>Kategori</th>
                    <th className="bom-num">Jml</th>
                  </tr>
                </thead>
                <tbody>
                  {bom.map((item) => (
                    <tr key={item.typeId}>
                      <td>{item.name}</td>
                      <td className="mono-num">{item.typeId}</td>
                      <td>{item.category}</td>
                      <td className="bom-num mono-num">{item.qty}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
