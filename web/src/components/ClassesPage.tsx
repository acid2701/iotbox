import React, { useCallback, useEffect, useState } from 'react';
import {
  addProjectToClass,
  createClass,
  deleteClassById,
  fetchClassDetail,
  fetchClasses,
  joinClassByCode,
  patchClass,
  removeClassMember,
  removeProjectFromClass,
  updateClassMemberRole,
} from '../api';
import {
  AuthMeResponse,
  ClassDetailResponse,
  ClassSummary,
  ProjectSummary,
  ThemeMode,
} from '../types';
import {
  BrandCircuitIcon,
  CheckIcon,
  CloseIcon,
  CopyIcon,
  FeedGridIcon,
  ForkIcon,
  MoonIcon,
  PlusIcon,
  RotateCcwIcon,
  SunIcon,
  TrashIcon,
  UserIcon,
  UsersGroupIcon,
} from './Icons';

interface ClassesPageProps {
  theme: ThemeMode;
  onToggleTheme: () => void;
  auth: AuthMeResponse | null;
  myCloudProjects: ProjectSummary[];
  onNavigate: (path: string) => void;
  onOpenAuth: () => void;
  onForkSlug: (slug: string) => Promise<void>;
  onRefreshCloud: () => void;
}

const ROLE_LABEL: Record<string, string> = {
  owner: 'Pemilik',
  teacher: 'Pengajar',
  member: 'Anggota',
};

export const ClassesPage: React.FC<ClassesPageProps> = ({
  theme,
  onToggleTheme,
  auth,
  myCloudProjects,
  onNavigate,
  onOpenAuth,
  onForkSlug,
  onRefreshCloud,
}) => {
  const [classes, setClasses] = useState<ClassSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [activeClassId, setActiveClassId] = useState<string | null>(null);
  const [detail, setDetail] = useState<ClassDetailResponse | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);

  const [createOpen, setCreateOpen] = useState(false);
  const [newName, setNewName] = useState('');
  const [newDesc, setNewDesc] = useState('');
  const [joinOpen, setJoinOpen] = useState(false);
  const [joinCode, setJoinCode] = useState('');
  const [busy, setBusy] = useState(false);

  const [addSlug, setAddSlug] = useState('');
  const [addNote, setAddNote] = useState('');
  const [copiedCode, setCopiedCode] = useState(false);

  const signedIn = Boolean(auth?.user);

  const loadClasses = useCallback(async () => {
    if (!signedIn) {
      setClasses([]);
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const res = await fetchClasses();
      setClasses(res.items);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Gagal memuat daftar kelas.');
    } finally {
      setLoading(false);
    }
  }, [signedIn]);

  const loadDetail = useCallback(async (id: string) => {
    setActiveClassId(id);
    setDetailLoading(true);
    setError(null);
    try {
      const d = await fetchClassDetail(id);
      setDetail(d);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Gagal membuka detail kelas.');
      setActiveClassId(null);
    } finally {
      setDetailLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadClasses();
  }, [loadClasses]);

  useEffect(() => {
    if (activeClassId) onRefreshCloud();
  }, [activeClassId, onRefreshCloud]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (createOpen) setCreateOpen(false);
      if (joinOpen) setJoinOpen(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [createOpen, joinOpen]);

  async function handleCreateClass(e: React.FormEvent) {
    e.preventDefault();
    if (!newName.trim()) return;
    setBusy(true);
    setError(null);
    try {
      const created = await createClass({ name: newName.trim(), description: newDesc.trim() });
      setCreateOpen(false);
      setNewName('');
      setNewDesc('');
      setNotice(`Kelas "${created.name}" berhasil dibuat.`);
      await loadClasses();
      await loadDetail(created.id);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal membuat kelas.');
    } finally {
      setBusy(false);
    }
  }

  async function handleJoinClass(e: React.FormEvent) {
    e.preventDefault();
    if (!joinCode.trim()) return;
    setBusy(true);
    setError(null);
    try {
      const res = await joinClassByCode(joinCode.trim());
      setJoinOpen(false);
      setJoinCode('');
      setNotice(
        res.alreadyMember
          ? `Anda sudah tergabung di "${res.name}".`
          : `Berhasil bergabung ke "${res.name}".`,
      );
      await loadClasses();
      await loadDetail(res.classId);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Kode undangan tidak valid.');
    } finally {
      setBusy(false);
    }
  }

  async function handleCopyInvite(code: string) {
    try {
      await navigator.clipboard.writeText(code);
      setCopiedCode(true);
      setTimeout(() => setCopiedCode(false), 1800);
    } catch {
      setNotice(`Kode undangan: ${code}`);
    }
  }

  async function handleRegenerateCode() {
    if (!detail) return;
    try {
      const res = await patchClass(detail.class.id, { regenerateCode: true });
      setDetail((prev) =>
        prev ? { ...prev, class: { ...prev.class, inviteCode: res.inviteCode } } : prev,
      );
      setNotice('Kode undangan kelas diperbarui.');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mengganti kode undangan.');
    }
  }

  async function handleAddProject(e: React.FormEvent) {
    e.preventDefault();
    if (!detail || !addSlug.trim()) return;
    setBusy(true);
    setError(null);
    try {
      await addProjectToClass(detail.class.id, addSlug.trim(), addNote.trim());
      setAddSlug('');
      setAddNote('');
      setNotice('Proyek ditambahkan ke koleksi praktikum.');
      await loadDetail(detail.class.id);
      await loadClasses();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal menambahkan proyek ke kelas.');
    } finally {
      setBusy(false);
    }
  }

  async function handleRemoveProject(slug: string) {
    if (!detail) return;
    try {
      await removeProjectFromClass(detail.class.id, slug);
      await loadDetail(detail.class.id);
      await loadClasses();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal menghapus proyek dari kelas.');
    }
  }

  async function handleToggleRole(userId: string, nextRole: 'teacher' | 'member') {
    if (!detail) return;
    try {
      await updateClassMemberRole(detail.class.id, userId, nextRole);
      await loadDetail(detail.class.id);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mengubah role anggota.');
    }
  }

  async function handleRemoveMember(userId: string, selfLeave: boolean) {
    if (!detail) return;
    try {
      await removeClassMember(detail.class.id, userId);
      if (selfLeave) {
        setActiveClassId(null);
        setDetail(null);
        setNotice('Anda telah keluar dari kelas.');
      }
      await loadClasses();
      if (!selfLeave) await loadDetail(detail.class.id);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal memproses anggota.');
    }
  }

  async function handleDeleteClass() {
    if (!detail) return;
    if (!window.confirm(`Hapus kelas "${detail.class.name}" beserta seluruh daftar anggota dan koleksinya?`)) {
      return;
    }
    try {
      await deleteClassById(detail.class.id);
      setActiveClassId(null);
      setDetail(null);
      setNotice('Kelas dihapus.');
      await loadClasses();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal menghapus kelas.');
    }
  }

  const isOwner = detail?.class.role === 'owner' || auth?.user?.role === 'superadmin';
  const isStaff = isOwner || detail?.class.role === 'teacher';

  return (
    <div className="admin-shell">
      <header className="topbar community-topbar">
        <div className="topbar-left">
          <a
            href="/"
            className="brand-mark"
            onClick={(e) => {
              e.preventDefault();
              onNavigate('/');
            }}
          >
            <BrandCircuitIcon size={18} className="brand-icon" />
            <span className="brand-name">Kanvas IoT</span>
          </a>
          <nav className="community-nav" aria-label="Navigasi utama">
            <a
              href="/feed"
              className="community-nav-link"
              onClick={(e) => {
                e.preventDefault();
                onNavigate('/feed');
              }}
            >
              <FeedGridIcon size={14} />
              <span>Feed</span>
            </a>
            <a
              href="/classes"
              className="community-nav-link is-active"
              aria-current="page"
              onClick={(e) => {
                e.preventDefault();
                onNavigate('/classes');
              }}
            >
              <UsersGroupIcon size={14} />
              <span>Kelas</span>
            </a>
          </nav>
        </div>
        <div className="topbar-actions">
          {signedIn && (
            <>
              <button type="button" className="btn-secondary" onClick={() => setJoinOpen(true)}>
                <span>Gabung</span>
              </button>
              <button type="button" className="btn-primary" onClick={() => setCreateOpen(true)}>
                <PlusIcon size={14} />
                <span className="hide-on-xs">Buat Kelas</span>
              </button>
            </>
          )}
          <button
            type="button"
            className="btn-secondary icon-btn"
            aria-label={auth?.user ? `Akun ${auth.user.name}` : 'Masuk akun'}
            onClick={onOpenAuth}
          >
            <UserIcon size={15} />
          </button>
          <button
            type="button"
            className="btn-secondary icon-btn"
            aria-label={theme === 'dark' ? 'Ganti ke Mode Terang' : 'Ganti ke Mode Gelap'}
            onClick={onToggleTheme}
          >
            {theme === 'dark' ? <SunIcon size={16} /> : <MoonIcon size={16} />}
          </button>
        </div>
      </header>

      <main className="admin-main">
        <div className="community-container">
          {notice && (
            <div className="status-banner is-ok" role="status">
              <span>{notice}</span>
              <button
                type="button"
                className="banner-close-btn"
                aria-label="Tutup pesan"
                onClick={() => setNotice(null)}
              >
                <CloseIcon size={14} />
              </button>
            </div>
          )}
          {error && (
            <div className="status-banner is-error" role="alert">
              <span>{error}</span>
            </div>
          )}

          {!signedIn ? (
            <div className="admin-guard-card">
              <h1>Kelas &amp; Komunitas Praktikum</h1>
              <p>
                Masuk dengan akun Google atau GitHub untuk membuat ruang kelas, membagikan kode undangan, mengelola role pengajar/anggota, dan mengumpulkan proyek praktikum siswa.
              </p>
              <button type="button" className="btn-primary" onClick={onOpenAuth}>
                <UserIcon size={14} />
                <span>Masuk Akun</span>
              </button>
            </div>
          ) : activeClassId && detail ? (
            <div className="admin-section">
              <div className="community-head">
                <div>
                  <button
                    type="button"
                    className="mini-btn"
                    onClick={() => {
                      setActiveClassId(null);
                      setDetail(null);
                    }}
                  >
                    Kembali ke Daftar Kelas
                  </button>
                  <h1 className="class-detail-title">{detail.class.name}</h1>
                  {detail.class.description && (
                    <p className="community-sub">{detail.class.description}</p>
                  )}
                </div>
                <div className="class-head-meta">
                  <span className="feed-board-tag">{ROLE_LABEL[detail.class.role] ?? detail.class.role}</span>
                  {isOwner ? (
                    <button type="button" className="btn-secondary is-danger-outline" onClick={() => void handleDeleteClass()}>
                      <TrashIcon size={14} />
                      <span>Hapus Kelas</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="btn-secondary"
                      onClick={() => auth?.user && void handleRemoveMember(auth.user.id, true)}
                    >
                      Keluar Kelas
                    </button>
                  )}
                </div>
              </div>

              {detail.class.inviteCode && (
                <section className="admin-panel-card class-invite-card">
                  <div>
                    <h2>Kode Undangan Kelas</h2>
                    <p className="admin-muted">Bagikan kode ini agar peserta dapat bergabung di halaman Kelas.</p>
                  </div>
                  <div className="class-invite-actions">
                    <code className="class-invite-code mono-num">{detail.class.inviteCode}</code>
                    <button
                      type="button"
                      className="btn-secondary"
                      onClick={() => detail.class.inviteCode && void handleCopyInvite(detail.class.inviteCode)}
                    >
                      {copiedCode ? <CheckIcon size={14} /> : <CopyIcon size={14} />}
                      <span>{copiedCode ? 'Tersalin' : 'Salin'}</span>
                    </button>
                    {isStaff && (
                      <button
                        type="button"
                        className="btn-secondary"
                        title="Buat ulang kode undangan"
                        onClick={() => void handleRegenerateCode()}
                      >
                        <RotateCcwIcon size={14} />
                        <span>Acak Ulang</span>
                      </button>
                    )}
                  </div>
                </section>
              )}

              <section className="admin-panel-card">
                <h2>Koleksi Praktikum ({detail.projects.length})</h2>
                <form className="class-add-proj-form" onSubmit={(e) => void handleAddProject(e)}>
                  {myCloudProjects.length > 0 && (
                    <select
                      className="vis-select"
                      aria-label="Pilih proyek cloud untuk ditambahkan"
                      value={addSlug}
                      onChange={(e) => setAddSlug(e.target.value)}
                    >
                      <option value="">Pilih dari proyek cloud...</option>
                      {myCloudProjects.map((p) => (
                        <option key={p.slug} value={p.slug}>
                          {p.title} (/p/{p.slug})
                        </option>
                      ))}
                    </select>
                  )}
                  <input
                    type="text"
                    className="text-input"
                    aria-label="Slug proyek"
                    placeholder="Slug proyek (mis. a1b2c3d4)"
                    value={addSlug}
                    onChange={(e) => setAddSlug(e.target.value)}
                  />
                  <input
                    type="text"
                    className="text-input"
                    aria-label="Catatan tugas atau modul"
                    placeholder="Catatan modul (opsional)"
                    maxLength={240}
                    value={addNote}
                    onChange={(e) => setAddNote(e.target.value)}
                  />
                  <button type="submit" className="btn-primary" disabled={busy || !addSlug.trim()}>
                    <PlusIcon size={14} />
                    <span>Tambah</span>
                  </button>
                </form>

                {detail.projects.length === 0 ? (
                  <p className="empty-hint">Belum ada rangkaian praktikum di kelas ini.</p>
                ) : (
                  <div className="admin-table-wrap">
                    <table className="admin-table">
                      <thead>
                        <tr>
                          <th>Proyek</th>
                          <th>Board</th>
                          <th>Catatan</th>
                          <th>Aksi</th>
                        </tr>
                      </thead>
                      <tbody>
                        {detail.projects.map((p) => (
                          <tr key={p.projectSlug}>
                            <td>
                              <div className="admin-user-cell">
                                <strong>{p.title}</strong>
                                <span className="admin-muted mono-num">/p/{p.projectSlug} · {p.addedByName}</span>
                              </div>
                            </td>
                            <td className="admin-nowrap">
                              {p.board === 'esp8266:esp8266:nodemcuv2'
                                ? 'NODEMCU'
                                : p.board === 'esp8266:esp8266:d1_mini'
                                  ? 'D1 MINI'
                                  : p.board === 'esp32:esp32:esp32'
                                    ? 'ESP32'
                                    : p.board === 'esp32:esp32:esp32cam'
                                      ? 'ESP32-CAM'
                                      : p.board === 'rp2040:rp2040:rpipico'
                                        ? 'PICO'
                                        : p.board.startsWith('STMicroelectronics:')
                                          ? 'STM32'
                                          : p.board.replace('arduino:avr:', '').toUpperCase()}
                            </td>
                            <td className="admin-detail-cell">{p.note || '-'}</td>
                            <td>
                              <div className="admin-row-actions">
                                <button type="button" className="mini-btn" onClick={() => onNavigate(`/p/${p.projectSlug}`)}>
                                  Buka
                                </button>
                                <button type="button" className="mini-btn" onClick={() => void onForkSlug(p.projectSlug)}>
                                  <ForkIcon size={12} />
                                  <span>Fork</span>
                                </button>
                                {p.canRemove && (
                                  <button
                                    type="button"
                                    className="mini-btn is-danger"
                                    onClick={() => void handleRemoveProject(p.projectSlug)}
                                  >
                                    Hapus
                                  </button>
                                )}
                              </div>
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </section>

              <section className="admin-panel-card">
                <h2>Anggota Kelas ({detail.members.length})</h2>
                <div className="admin-table-wrap">
                  <table className="admin-table">
                    <thead>
                      <tr>
                        <th>Nama</th>
                        <th>Role</th>
                        <th>Aksi</th>
                      </tr>
                    </thead>
                    <tbody>
                      {detail.members.map((m) => (
                        <tr key={m.userId}>
                          <td>
                            <div className="admin-user-cell">
                              <strong>{m.name}</strong>
                              {m.email && <span className="admin-muted">{m.email}</span>}
                            </div>
                          </td>
                          <td>
                            <span className="feed-board-tag">{ROLE_LABEL[m.role] ?? m.role}</span>
                          </td>
                          <td>
                            <div className="admin-row-actions">
                              {isOwner && m.role !== 'owner' && (
                                <button
                                  type="button"
                                  className="mini-btn"
                                  onClick={() =>
                                    void handleToggleRole(
                                      m.userId,
                                      m.role === 'teacher' ? 'member' : 'teacher',
                                    )
                                  }
                                >
                                  {m.role === 'teacher' ? 'Jadikan Anggota' : 'Jadikan Pengajar'}
                                </button>
                              )}
                              {isStaff && m.role !== 'owner' && m.userId !== auth?.user?.id && (
                                <button
                                  type="button"
                                  className="mini-btn is-danger"
                                  onClick={() => void handleRemoveMember(m.userId, false)}
                                >
                                  Keluarkan
                                </button>
                              )}
                            </div>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            </div>
          ) : detailLoading ? (
            <div className="admin-empty" role="status">Memuat detail kelas...</div>
          ) : (
            <>
              <div className="community-head">
                <div>
                  <h1>Kelas Saya</h1>
                  <p className="community-sub">
                    Kelola koleksi praktikum, kode undangan, dan role pengajar atau anggota.
                  </p>
                </div>
                <span className="admin-muted mono-num">{classes.length} kelas</span>
              </div>

              {loading ? (
                <div className="admin-empty" role="status">Memuat daftar kelas...</div>
              ) : classes.length === 0 ? (
                <div className="admin-empty community-empty">
                  <p>Anda belum membuat atau bergabung ke kelas mana pun.</p>
                  <div className="community-empty-actions">
                    <button type="button" className="btn-primary" onClick={() => setCreateOpen(true)}>
                      <PlusIcon size={14} />
                      <span>Buat Kelas Baru</span>
                    </button>
                    <button type="button" className="btn-secondary" onClick={() => setJoinOpen(true)}>
                      Gabung dengan Kode
                    </button>
                  </div>
                </div>
              ) : (
                <div className="classes-grid">
                  {classes.map((cls) => (
                    <article key={cls.id} className="class-card">
                      <div className="feed-card-meta-top">
                        <span className="feed-board-tag">{ROLE_LABEL[cls.role] ?? cls.role}</span>
                        {cls.inviteCode && (
                          <code className="admin-code mono-num">{cls.inviteCode}</code>
                        )}
                      </div>
                      <h2>{cls.name}</h2>
                      {cls.description && <p className="feed-card-desc">{cls.description}</p>}
                      <div className="feed-card-stats">
                        <span className="admin-muted mono-num">{cls.memberCount} anggota</span>
                        <span className="admin-muted mono-num">{cls.projectCount} proyek</span>
                      </div>
                      <button
                        type="button"
                        className="btn-secondary"
                        onClick={() => void loadDetail(cls.id)}
                      >
                        Buka Kelas
                      </button>
                    </article>
                  ))}
                </div>
              )}
            </>
          )}
        </div>
      </main>

      {createOpen && (
        <div
          className="modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-labelledby="cls-create-title"
          onClick={() => setCreateOpen(false)}
        >
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="modal-head">
              <h2 id="cls-create-title">Buat Kelas Baru</h2>
              <button type="button" className="mini-btn icon-btn" aria-label="Tutup" onClick={() => setCreateOpen(false)}>
                <CloseIcon size={15} />
              </button>
            </div>
            <form className="admin-form-grid" onSubmit={(e) => void handleCreateClass(e)}>
              <div className="admin-field">
                <label htmlFor="cls-name">Nama Kelas</label>
                <input
                  id="cls-name"
                  type="text"
                  className="text-input"
                  required
                  maxLength={80}
                  placeholder="mis. Praktikum Mikrokontroler XI"
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                />
              </div>
              <div className="admin-field">
                <label htmlFor="cls-desc">Deskripsi (opsional)</label>
                <textarea
                  id="cls-desc"
                  className="text-input comment-textarea"
                  rows={3}
                  maxLength={500}
                  placeholder="Ringkasan materi atau jadwal pertemuan..."
                  value={newDesc}
                  onChange={(e) => setNewDesc(e.target.value)}
                />
              </div>
              <div className="modal-actions">
                <button type="button" className="btn-secondary" onClick={() => setCreateOpen(false)}>
                  Batal
                </button>
                <button type="submit" className="btn-primary" disabled={busy}>
                  {busy ? 'Membuat...' : 'Buat Kelas'}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {joinOpen && (
        <div
          className="modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-labelledby="cls-join-title"
          onClick={() => setJoinOpen(false)}
        >
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="modal-head">
              <h2 id="cls-join-title">Gabung Kelas</h2>
              <button type="button" className="mini-btn icon-btn" aria-label="Tutup" onClick={() => setJoinOpen(false)}>
                <CloseIcon size={15} />
              </button>
            </div>
            <form className="admin-form-grid" onSubmit={(e) => void handleJoinClass(e)}>
              <div className="admin-field">
                <label htmlFor="cls-invite">Kode Undangan</label>
                <input
                  id="cls-invite"
                  type="text"
                  className="text-input mono-num"
                  required
                  maxLength={16}
                  placeholder="mis. K7M9P2QR"
                  value={joinCode}
                  onChange={(e) => setJoinCode(e.target.value.toUpperCase())}
                />
              </div>
              <div className="modal-actions">
                <button type="button" className="btn-secondary" onClick={() => setJoinOpen(false)}>
                  Batal
                </button>
                <button type="submit" className="btn-primary" disabled={busy}>
                  {busy ? 'Bergabung...' : 'Gabung Sekarang'}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
};
