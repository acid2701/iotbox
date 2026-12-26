import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  deleteFeedComment,
  fetchFeedDetail,
  fetchFeedList,
  publishToFeed,
  postFeedComment,
  toggleFeedReaction,
  unpublishFromFeed,
} from '../api';
import { getEditToken } from '../storage';
import {
  AuthMeResponse,
  CatalogComponent,
  FeedCategory,
  FeedDetailResponse,
  FeedPostItem,
  ProjectSummary,
  ThemeMode,
} from '../types';
import {
  BookmarkIcon,
  BrandCircuitIcon,
  CloseIcon,
  FeedGridIcon,
  ForkIcon,
  HeartIcon,
  MessageIcon,
  MoonIcon,
  PlusIcon,
  SearchIcon,
  SunIcon,
  TrashIcon,
  UserIcon,
  UsersGroupIcon,
} from './Icons';
import { SchematicThumb } from './SchematicThumb';

interface FeedPageProps {
  theme: ThemeMode;
  onToggleTheme: () => void;
  auth: AuthMeResponse | null;
  catalog: CatalogComponent[];
  myCloudProjects: ProjectSummary[];
  onNavigate: (path: string) => void;
  onOpenAuth: () => void;
  onForkSlug: (slug: string) => Promise<void>;
  onRefreshCloud: () => void;
}

const CATEGORY_OPTIONS: Array<{ id: 'all' | FeedCategory; label: string }> = [
  { id: 'all', label: 'Semua' },
  { id: 'pembelajaran', label: 'Pembelajaran' },
  { id: 'sensor', label: 'Sensor' },
  { id: 'display', label: 'Layar' },
  { id: 'otomasi', label: 'Otomasi' },
  { id: 'robotik', label: 'Robotik' },
  { id: 'umum', label: 'Umum' },
];

const BOARD_LABELS: Record<string, string> = {
  'arduino:avr:uno': 'UNO',
  'arduino:avr:nano': 'Nano',
  'arduino:avr:mega': 'Mega',
  'esp8266:esp8266:nodemcuv2': 'NodeMCU',
  'esp8266:esp8266:d1_mini': 'D1 Mini',
  'esp32:esp32:esp32': 'ESP32',
  'esp32:esp32:esp32cam': 'ESP32-CAM',
  'rp2040:rp2040:rpipico': 'Pico',
  'STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8': 'STM32',
};

function formatShortDate(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  return d.toLocaleDateString('id-ID', { day: 'numeric', month: 'short', year: 'numeric' });
}

export const FeedPage: React.FC<FeedPageProps> = ({
  theme,
  onToggleTheme,
  auth,
  catalog,
  myCloudProjects,
  onNavigate,
  onOpenAuth,
  onForkSlug,
  onRefreshCloud,
}) => {
  const [items, setItems] = useState<FeedPostItem[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [query, setQuery] = useState('');
  const [category, setCategory] = useState<'all' | FeedCategory>('all');
  const [board, setBoard] = useState('all');
  const [sort, setSort] = useState<'latest' | 'popular'>('latest');
  const [savedOnly, setSavedOnly] = useState(false);

  const [activeSlug, setActiveSlug] = useState<string | null>(null);
  const [detail, setDetail] = useState<FeedDetailResponse | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [commentText, setCommentText] = useState('');
  const [replyToId, setReplyToId] = useState<number | null>(null);
  const [commentBusy, setCommentBusy] = useState(false);

  const [publishOpen, setPublishOpen] = useState(false);
  const [pubSlug, setPubSlug] = useState('');
  const [pubTitle, setPubTitle] = useState('');
  const [pubDesc, setPubDesc] = useState('');
  const [pubCat, setPubCat] = useState<FeedCategory>('pembelajaran');
  const [pubBusy, setPubBusy] = useState(false);

  const compNameMap = useMemo(() => new Map(catalog.map((c) => [c.id, c.name.id])), [catalog]);

  const loadList = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await fetchFeedList({
        q: query,
        category,
        board,
        sort,
        saved: savedOnly,
      });
      setItems(res.items);
      setTotal(res.total);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Gagal memuat Feed Karya.');
    } finally {
      setLoading(false);
    }
  }, [query, category, board, sort, savedOnly]);

  useEffect(() => {
    const t = setTimeout(() => void loadList(), 150);
    return () => clearTimeout(t);
  }, [loadList]);

  useEffect(() => {
    if (!publishOpen) return;
    onRefreshCloud();
  }, [publishOpen, onRefreshCloud]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      if (publishOpen) setPublishOpen(false);
      else if (activeSlug) setActiveSlug(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [publishOpen, activeSlug]);

  async function openDetail(slug: string) {
    setActiveSlug(slug);
    setDetail(null);
    setDetailLoading(true);
    setCommentText('');
    setReplyToId(null);
    try {
      const d = await fetchFeedDetail(slug);
      setDetail(d);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Gagal membuka detail karya.');
      setActiveSlug(null);
    } finally {
      setDetailLoading(false);
    }
  }

  async function handleReact(slug: string, kind: 'like' | 'bookmark') {
    if (!auth?.user) {
      setNotice('Masuk akun terlebih dahulu untuk menyukai atau menyimpan karya.');
      onOpenAuth();
      return;
    }
    try {
      const res = await toggleFeedReaction(slug, kind);
      setItems((prev) =>
        prev.map((p) => {
          if (p.slug !== slug) return p;
          return kind === 'like'
            ? { ...p, likedByMe: res.active, likesCount: res.count }
            : { ...p, bookmarkedByMe: res.active, bookmarksCount: res.count };
        }),
      );
      setDetail((prev) => {
        if (!prev || prev.post.slug !== slug) return prev;
        return {
          ...prev,
          post:
            kind === 'like'
              ? { ...prev.post, likedByMe: res.active, likesCount: res.count }
              : { ...prev.post, bookmarkedByMe: res.active, bookmarksCount: res.count },
        };
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Gagal memperbarui reaksi.');
    }
  }

  async function handleCommentSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!detail) return;
    if (!auth?.user) {
      onOpenAuth();
      return;
    }
    const text = commentText.trim();
    if (!text) return;
    setCommentBusy(true);
    setError(null);
    try {
      const created = await postFeedComment(detail.post.slug, text, replyToId);
      setDetail((prev) =>
        prev
          ? {
              post: { ...prev.post, commentsCount: prev.post.commentsCount + 1 },
              comments: [...prev.comments, created],
            }
          : prev,
      );
      setItems((prev) =>
        prev.map((p) =>
          p.slug === detail.post.slug ? { ...p, commentsCount: p.commentsCount + 1 } : p,
        ),
      );
      setCommentText('');
      setReplyToId(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mengirim komentar.');
    } finally {
      setCommentBusy(false);
    }
  }

  async function handleDeleteComment(commentId: number) {
    if (!detail) return;
    try {
      const res = await deleteFeedComment(detail.post.slug, commentId);
      setDetail((prev) =>
        prev
          ? {
              post: { ...prev.post, commentsCount: res.commentsCount },
              comments: prev.comments.filter((c) => c.id !== commentId && c.parentId !== commentId),
            }
          : prev,
      );
      setItems((prev) =>
        prev.map((p) =>
          p.slug === detail.post.slug ? { ...p, commentsCount: res.commentsCount } : p,
        ),
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal menghapus komentar.');
    }
  }

  async function handlePublish(e: React.FormEvent) {
    e.preventDefault();
    const slugClean = pubSlug.trim().split('/').filter(Boolean).pop() ?? '';
    if (!slugClean) {
      setError('Pilih proyek cloud atau isi slug /p/:slug terlebih dahulu.');
      return;
    }
    setPubBusy(true);
    setError(null);
    try {
      const res = await publishToFeed(
        {
          slug: slugClean,
          title: pubTitle.trim() || undefined,
          description: pubDesc.trim(),
          category: pubCat,
        },
        getEditToken(slugClean),
      );
      setPublishOpen(false);
      setPubSlug('');
      setPubTitle('');
      setPubDesc('');
      setNotice(
        res.updated
          ? 'Karya di Feed diperbarui.'
          : 'Karya berhasil diterbitkan ke Feed publik.',
      );
      await loadList();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal menerbitkan karya.');
    } finally {
      setPubBusy(false);
    }
  }

  async function handleUnpublish(slug: string) {
    try {
      await unpublishFromFeed(slug, getEditToken(slug));
      setActiveSlug(null);
      setNotice('Karya ditarik dari Feed (proyek asli tetap tersimpan).');
      await loadList();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal menghapus karya dari Feed.');
    }
  }

  const rootComments = detail ? detail.comments.filter((c) => c.parentId === null) : [];
  const repliesByParent = useMemo(() => {
    const map = new Map<number, typeof rootComments>();
    if (!detail) return map;
    for (const c of detail.comments) {
      if (c.parentId !== null) {
        const list = map.get(c.parentId) ?? [];
        list.push(c);
        map.set(c.parentId, list);
      }
    }
    return map;
  }, [detail]);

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
              className="community-nav-link is-active"
              aria-current="page"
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
              className="community-nav-link"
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
          <button
            type="button"
            className="btn-primary"
            onClick={() => setPublishOpen(true)}
          >
            <PlusIcon size={14} />
            <span className="hide-on-xs">Terbitkan</span>
          </button>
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
          <div className="community-head">
            <div>
              <h1>Feed Karya</h1>
              <p className="community-sub">
                Rangkaian publik lengkap dengan Auto-BOM, diskusi, dan salin langsung ke Lab.
              </p>
            </div>
            <span className="admin-muted mono-num">{total} karya</span>
          </div>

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

          <div className="community-filters">
            <div className="search-wrap community-search">
              <SearchIcon size={14} className="search-icon" />
              <input
                type="search"
                className="search-input"
                aria-label="Cari karya di Feed"
                placeholder="Cari judul, deskripsi, atau pembuat..."
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
            </div>
            <select
              className="vis-select community-select"
              aria-label="Filter board"
              value={board}
              onChange={(e) => setBoard(e.target.value)}
            >
              <option value="all">Semua Board</option>
              <option value="arduino:avr:uno">Arduino UNO</option>
              <option value="arduino:avr:nano">Arduino Nano</option>
              <option value="arduino:avr:mega">Arduino Mega</option>
              <option value="esp8266:esp8266:nodemcuv2">NodeMCU ESP8266</option>
              <option value="esp8266:esp8266:d1_mini">Wemos D1 Mini</option>
              <option value="esp32:esp32:esp32">ESP32 DevKit V1</option>
              <option value="esp32:esp32:esp32cam">ESP32-CAM</option>
              <option value="rp2040:rp2040:rpipico">Raspberry Pi Pico</option>
              <option value="STMicroelectronics:stm32:GenF1:pnum=BLUEPILL_F103C8">STM32 Blue Pill</option>
            </select>
            <select
              className="vis-select community-select"
              aria-label="Urutkan karya"
              value={sort}
              onChange={(e) => setSort(e.target.value as 'latest' | 'popular')}
            >
              <option value="latest">Terbaru</option>
              <option value="popular">Populer</option>
            </select>
            {auth?.user && (
              <button
                type="button"
                className={`btn-secondary community-saved-btn ${savedOnly ? 'is-toggled' : ''}`}
                aria-pressed={savedOnly}
                onClick={() => setSavedOnly((v) => !v)}
              >
                <BookmarkIcon size={14} filled={savedOnly} />
                <span>Disimpan</span>
              </button>
            )}
          </div>

          <div className="admin-tabs" role="tablist" aria-label="Kategori karya">
            {CATEGORY_OPTIONS.map((opt) => (
              <button
                key={opt.id}
                type="button"
                role="tab"
                aria-selected={category === opt.id}
                className={`admin-tab ${category === opt.id ? 'is-active' : ''}`}
                onClick={() => setCategory(opt.id)}
              >
                {opt.label}
              </button>
            ))}
          </div>

          {loading ? (
            <div className="admin-empty" role="status">Memuat daftar karya publik...</div>
          ) : items.length === 0 ? (
            <div className="admin-empty community-empty">
              <p>
                {query || category !== 'all' || board !== 'all' || savedOnly
                  ? 'Tidak ada karya yang cocok dengan filter ini.'
                  : 'Belum ada karya yang diterbitkan ke Feed publik.'}
              </p>
              <div className="community-empty-actions">
                {(query || category !== 'all' || board !== 'all' || savedOnly) ? (
                  <button
                    type="button"
                    className="btn-secondary"
                    onClick={() => {
                      setQuery('');
                      setCategory('all');
                      setBoard('all');
                      setSavedOnly(false);
                    }}
                  >
                    Reset Filter
                  </button>
                ) : (
                  <button type="button" className="btn-primary" onClick={() => setPublishOpen(true)}>
                    <PlusIcon size={14} />
                    <span>Terbitkan Karya Pertama</span>
                  </button>
                )}
              </div>
            </div>
          ) : (
            <div className="feed-grid">
              {items.map((post) => (
                <article key={post.slug} className="feed-card">
                  <button
                    type="button"
                    className="feed-card-thumb-btn"
                    onClick={() => void openDetail(post.slug)}
                    aria-label={`Lihat detail ${post.title}`}
                  >
                    <SchematicThumb thumb={post.thumb} title={post.title} />
                  </button>
                  <div className="feed-card-body">
                    <div className="feed-card-meta-top">
                      <span className="feed-board-tag">{BOARD_LABELS[post.board] ?? post.board}</span>
                      <span className="admin-muted">{post.category}</span>
                    </div>
                    <button
                      type="button"
                      className="feed-card-title-btn"
                      onClick={() => void openDetail(post.slug)}
                    >
                      {post.title}
                    </button>
                    {post.description && (
                      <p className="feed-card-desc">{post.description}</p>
                    )}
                    <div className="feed-card-stats">
                      <span className="admin-muted">{post.authorName}</span>
                      <span className="admin-muted mono-num">
                        {post.componentCount} komp · {post.wireCount} kabel
                      </span>
                    </div>
                    <div className="feed-card-actions">
                      <button
                        type="button"
                        className={`mini-btn feed-stat-btn ${post.likedByMe ? 'is-liked' : ''}`}
                        aria-label={`Sukai ${post.title}`}
                        aria-pressed={post.likedByMe}
                        onClick={() => void handleReact(post.slug, 'like')}
                      >
                        <HeartIcon size={13} filled={post.likedByMe} />
                        <span className="mono-num">{post.likesCount}</span>
                      </button>
                      <button
                        type="button"
                        className="mini-btn feed-stat-btn"
                        aria-label={`Buka komentar ${post.title}`}
                        onClick={() => void openDetail(post.slug)}
                      >
                        <MessageIcon size={13} />
                        <span className="mono-num">{post.commentsCount}</span>
                      </button>
                      <button
                        type="button"
                        className={`mini-btn feed-stat-btn ${post.bookmarkedByMe ? 'is-saved' : ''}`}
                        aria-label={`Simpan ${post.title}`}
                        aria-pressed={post.bookmarkedByMe}
                        onClick={() => void handleReact(post.slug, 'bookmark')}
                      >
                        <BookmarkIcon size={13} filled={post.bookmarkedByMe} />
                      </button>
                      <button
                        type="button"
                        className="mini-btn feed-fork-btn"
                        onClick={() => void onForkSlug(post.slug)}
                      >
                        <ForkIcon size={13} />
                        <span>Fork</span>
                      </button>
                    </div>
                  </div>
                </article>
              ))}
            </div>
          )}
        </div>
      </main>

      {/* Modal Detail Karya */}
      {activeSlug && (
        <div
          className="modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-labelledby="feed-detail-title"
          onClick={() => setActiveSlug(null)}
        >
          <div className="modal-card modal-card-wide feed-detail-modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-head">
              <div>
                <h2 id="feed-detail-title">{detail?.post.title ?? 'Memuat karya...'}</h2>
                {detail && (
                  <p className="modal-sub">
                    Oleh {detail.post.authorName} · {BOARD_LABELS[detail.post.board] ?? detail.post.board} ·{' '}
                    {formatShortDate(detail.post.createdAt)} · {detail.post.views}x dilihat
                  </p>
                )}
              </div>
              <button
                type="button"
                className="mini-btn icon-btn"
                aria-label="Tutup detail karya"
                onClick={() => setActiveSlug(null)}
              >
                <CloseIcon size={15} />
              </button>
            </div>

            {detailLoading || !detail ? (
              <p className="empty-hint">Memuat skema, Auto-BOM, dan komentar...</p>
            ) : (
              <div className="feed-detail-body">
                <SchematicThumb thumb={detail.post.thumb} title={detail.post.title} className="is-detail" />

                {detail.post.description && (
                  <p className="feed-detail-desc">{detail.post.description}</p>
                )}

                <div className="feed-detail-cta-row">
                  <button
                    type="button"
                    className="btn-primary"
                    onClick={() => void onForkSlug(detail.post.slug)}
                  >
                    <ForkIcon size={14} />
                    <span>Fork ke Workspace</span>
                  </button>
                  <button
                    type="button"
                    className="btn-secondary"
                    onClick={() => {
                      setActiveSlug(null);
                      onNavigate(`/p/${detail.post.slug}`);
                    }}
                  >
                    Buka di Lab
                  </button>
                  <button
                    type="button"
                    className={`btn-secondary ${detail.post.likedByMe ? 'is-liked' : ''}`}
                    aria-pressed={detail.post.likedByMe}
                    onClick={() => void handleReact(detail.post.slug, 'like')}
                  >
                    <HeartIcon size={14} filled={detail.post.likedByMe} />
                    <span className="mono-num">{detail.post.likesCount}</span>
                  </button>
                  <button
                    type="button"
                    className={`btn-secondary ${detail.post.bookmarkedByMe ? 'is-saved' : ''}`}
                    aria-pressed={detail.post.bookmarkedByMe}
                    onClick={() => void handleReact(detail.post.slug, 'bookmark')}
                  >
                    <BookmarkIcon size={14} filled={detail.post.bookmarkedByMe} />
                    <span>{detail.post.bookmarkedByMe ? 'Tersimpan' : 'Simpan'}</span>
                  </button>
                  {detail.post.canEdit && (
                    <button
                      type="button"
                      className="btn-secondary is-danger-outline"
                      onClick={() => void handleUnpublish(detail.post.slug)}
                    >
                      <TrashIcon size={14} />
                      <span>Tarik dari Feed</span>
                    </button>
                  )}
                </div>

                <section className="feed-sub-section">
                  <h3>Auto-BOM ({detail.post.componentCount} komponen)</h3>
                  {detail.post.bom.length === 0 ? (
                    <p className="empty-hint">Belum ada komponen tercatat pada rangkaian ini.</p>
                  ) : (
                    <div className="admin-table-wrap">
                      <table className="admin-table">
                        <thead>
                          <tr>
                            <th>Komponen</th>
                            <th>Kode</th>
                            <th>Jumlah</th>
                          </tr>
                        </thead>
                        <tbody>
                          {detail.post.bom.map((b) => (
                            <tr key={b.typeId}>
                              <td>{compNameMap.get(b.typeId) ?? b.typeId}</td>
                              <td><code className="admin-code">{b.typeId}</code></td>
                              <td className="mono-num">{b.qty}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </section>

                <section className="feed-sub-section">
                  <h3>Diskusi ({detail.post.commentsCount})</h3>
                  <form className="comment-form" onSubmit={(e) => void handleCommentSubmit(e)}>
                    {replyToId !== null && (
                      <div className="reply-indicator">
                        <span>Membalas komentar #{replyToId}</span>
                        <button type="button" className="mini-btn" onClick={() => setReplyToId(null)}>
                          Batal
                        </button>
                      </div>
                    )}
                    <label htmlFor="feed-comment-input" className="sr-only">Tulis komentar</label>
                    <textarea
                      id="feed-comment-input"
                      className="text-input comment-textarea"
                      rows={2}
                      maxLength={1000}
                      placeholder={
                        auth?.user
                          ? 'Tulis pertanyaan, masukan, atau hasil uji rangkaian...'
                          : 'Masuk akun terlebih dahulu untuk mengirim komentar'
                      }
                      value={commentText}
                      onChange={(e) => setCommentText(e.target.value)}
                    />
                    <div className="comment-form-actions">
                      <button type="submit" className="btn-primary" disabled={commentBusy || !commentText.trim()}>
                        {auth?.user ? (commentBusy ? 'Mengirim...' : 'Kirim Komentar') : 'Masuk untuk Komentar'}
                      </button>
                    </div>
                  </form>

                  {rootComments.length === 0 ? (
                    <p className="empty-hint">Belum ada komentar. Mulai diskusi pertama tentang rangkaian ini.</p>
                  ) : (
                    <div className="comment-list">
                      {rootComments.map((c) => (
                        <div key={c.id} className="comment-item">
                          <div className="comment-head">
                            <strong>{c.authorName}</strong>
                            <span className="admin-muted">{formatShortDate(c.createdAt)}</span>
                          </div>
                          <p className="comment-body">{c.body}</p>
                          <div className="comment-actions">
                            {auth?.user && (
                              <button
                                type="button"
                                className="mini-btn"
                                onClick={() => setReplyToId(c.id)}
                              >
                                Balas
                              </button>
                            )}
                            {c.canDelete && (
                              <button
                                type="button"
                                className="mini-btn is-danger"
                                onClick={() => void handleDeleteComment(c.id)}
                              >
                                Hapus
                              </button>
                            )}
                          </div>
                          {(repliesByParent.get(c.id) ?? []).map((r) => (
                            <div key={r.id} className="comment-reply">
                              <div className="comment-head">
                                <strong>{r.authorName}</strong>
                                <span className="admin-muted">{formatShortDate(r.createdAt)}</span>
                              </div>
                              <p className="comment-body">{r.body}</p>
                              {r.canDelete && (
                                <button
                                  type="button"
                                  className="mini-btn is-danger"
                                  onClick={() => void handleDeleteComment(r.id)}
                                >
                                  Hapus
                                </button>
                              )}
                            </div>
                          ))}
                        </div>
                      ))}
                    </div>
                  )}
                </section>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Modal Terbitkan Karya */}
      {publishOpen && (
        <div
          className="modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-labelledby="pub-modal-title"
          onClick={() => setPublishOpen(false)}
        >
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="modal-head">
              <div>
                <h2 id="pub-modal-title">Terbitkan ke Feed</h2>
                <p className="modal-sub">
                  Pilih proyek cloud milik Anda. Proyek akan otomatis disetel ke publik dan Auto-BOM dihitung dari rangkaian.
                </p>
              </div>
              <button
                type="button"
                className="mini-btn icon-btn"
                aria-label="Tutup form terbitkan"
                onClick={() => setPublishOpen(false)}
              >
                <CloseIcon size={15} />
              </button>
            </div>
            <form className="admin-form-grid" onSubmit={(e) => void handlePublish(e)}>
              {myCloudProjects.length > 0 && (
                <div className="admin-field">
                  <label htmlFor="pub-pick">Pilih Proyek Cloud Anda</label>
                  <select
                    id="pub-pick"
                    className="vis-select"
                    value={pubSlug}
                    onChange={(e) => {
                      const val = e.target.value;
                      setPubSlug(val);
                      const picked = myCloudProjects.find((p) => p.slug === val);
                      if (picked && !pubTitle) setPubTitle(picked.title);
                    }}
                  >
                    <option value="">Pilih proyek...</option>
                    {myCloudProjects.map((p) => (
                      <option key={p.slug} value={p.slug}>
                        {p.title} (/p/{p.slug})
                      </option>
                    ))}
                  </select>
                </div>
              )}
              <div className="admin-field">
                <label htmlFor="pub-slug">Slug Proyek (/p/:slug)</label>
                <input
                  id="pub-slug"
                  type="text"
                  className="text-input"
                  placeholder="mis. a1b2c3d4"
                  required
                  value={pubSlug}
                  onChange={(e) => setPubSlug(e.target.value)}
                />
              </div>
              <div className="admin-field">
                <label htmlFor="pub-title">Judul Karya (opsional, default judul proyek)</label>
                <input
                  id="pub-title"
                  type="text"
                  className="text-input"
                  maxLength={100}
                  placeholder="mis. Palang Parkir Otomatis HC-SR04"
                  value={pubTitle}
                  onChange={(e) => setPubTitle(e.target.value)}
                />
              </div>
              <div className="admin-field">
                <label htmlFor="pub-cat">Kategori</label>
                <select
                  id="pub-cat"
                  className="vis-select"
                  value={pubCat}
                  onChange={(e) => setPubCat(e.target.value as FeedCategory)}
                >
                  {CATEGORY_OPTIONS.filter((o) => o.id !== 'all').map((o) => (
                    <option key={o.id} value={o.id}>
                      {o.label}
                    </option>
                  ))}
                </select>
              </div>
              <div className="admin-field">
                <label htmlFor="pub-desc">Deskripsi &amp; Cara Kerja</label>
                <textarea
                  id="pub-desc"
                  className="text-input comment-textarea"
                  rows={3}
                  maxLength={1000}
                  placeholder="Jelaskan fungsi rangkaian, koneksi pin penting, atau catatan perakitan..."
                  value={pubDesc}
                  onChange={(e) => setPubDesc(e.target.value)}
                />
              </div>
              <div className="modal-actions">
                <button type="button" className="btn-secondary" onClick={() => setPublishOpen(false)}>
                  Batal
                </button>
                <button type="submit" className="btn-primary" disabled={pubBusy}>
                  {pubBusy ? 'Menerbitkan...' : 'Terbitkan Sekarang'}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
};
