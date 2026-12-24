import {
  AdminOverview,
  AdminSettingsResponse,
  AdminUserItem,
  AuditLogItem,
  AuthMeResponse,
  CatalogComponent,
  CatalogLibrary,
  ClassDetailResponse,
  ClassSummary,
  CompileResult,
  FeedCommentItem,
  FeedDetailResponse,
  FeedPostItem,
  KanvasProject,
  MyProjectsResponse,
  ProjectVisibility,
  SharedProjectMeta,
} from './types';

export async function fetchCatalog(): Promise<{
  components: CatalogComponent[];
  libraries: CatalogLibrary[];
}> {
  const [compRes, libRes] = await Promise.all([
    fetch('/catalog/components.json'),
    fetch('/catalog/libraries.json'),
  ]);
  if (!compRes.ok || !libRes.ok) {
    throw new Error('Gagal memuat katalog komponen atau library.');
  }
  const compJson = (await compRes.json()) as { components: CatalogComponent[] };
  const libJson = (await libRes.json()) as { libraries: CatalogLibrary[] };
  return {
    components: compJson.components ?? [],
    libraries: libJson.libraries ?? [],
  };
}

export async function compileSketch(
  board: string,
  sketch: string,
): Promise<CompileResult> {
  const res = await fetch('/api/v1/compile', {
    method: 'POST',
    credentials: 'include',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ board, sketch }),
  });
  const text = await res.text();
  try {
    return JSON.parse(text) as CompileResult;
  } catch {
    return {
      ok: false,
      board,
      hex: null,
      hexBase64: null,
      binBase64: null,
      stdout: '',
      stderr: '',
      durationMs: 0,
      error: `Server compiler mengembalikan respons tidak valid (HTTP ${res.status}). Silakan coba lagi.`,
    };
  }
}

export async function fetchAuthMe(): Promise<AuthMeResponse> {
  const res = await fetch('/api/v1/auth/me', { credentials: 'include' });
  if (!res.ok) {
    throw new Error('Gagal memeriksa status sesi.');
  }
  return (await res.json()) as AuthMeResponse;
}

export async function logoutAccount(): Promise<void> {
  await fetch('/api/v1/auth/logout', {
    method: 'POST',
    credentials: 'include',
  });
}

export async function createSharedProject(
  project: KanvasProject,
  visibility: ProjectVisibility = 'unlisted',
): Promise<{
  slug: string;
  shareUrl: string;
  editToken: string;
  visibility: ProjectVisibility;
  updatedAt: string;
}> {
  const res = await fetch('/api/v1/projects', {
    method: 'POST',
    credentials: 'include',
    headers: {
      'Content-Type': 'application/json',
      'X-Project-Visibility': visibility,
    },
    body: JSON.stringify(project),
  });
  const data = (await res.json()) as {
    slug?: string;
    shareUrl?: string;
    editToken?: string;
    visibility?: ProjectVisibility;
    updatedAt?: string;
    error?: string;
  };
  if (!res.ok || !data.slug || !data.editToken) {
    throw new Error(data.error ?? 'Gagal membuat link berbagi.');
  }
  return {
    slug: data.slug,
    shareUrl: data.shareUrl ?? `/p/${data.slug}`,
    editToken: data.editToken,
    visibility: data.visibility ?? visibility,
    updatedAt: data.updatedAt ?? new Date().toISOString(),
  };
}

export async function updateSharedProject(
  slug: string,
  project: KanvasProject,
  editToken?: string | null,
  visibility?: ProjectVisibility,
): Promise<{ slug: string; visibility: ProjectVisibility; updatedAt: string }> {
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  if (editToken) headers['X-Edit-Token'] = editToken;
  if (visibility) headers['X-Project-Visibility'] = visibility;
  const res = await fetch(`/api/v1/projects/${encodeURIComponent(slug)}`, {
    method: 'PUT',
    credentials: 'include',
    headers,
    body: JSON.stringify(project),
  });
  const data = (await res.json()) as {
    slug?: string;
    visibility?: ProjectVisibility;
    updatedAt?: string;
    error?: string;
  };
  if (!res.ok || !data.slug) {
    throw new Error(data.error ?? 'Gagal memperbarui proyek bersama.');
  }
  return {
    slug: data.slug,
    visibility: data.visibility ?? visibility ?? 'unlisted',
    updatedAt: data.updatedAt ?? new Date().toISOString(),
  };
}

export async function listMyCloudProjects(): Promise<MyProjectsResponse> {
  const res = await fetch('/api/v1/projects/mine', { credentials: 'include' });
  if (!res.ok) {
    throw new Error('Gagal memuat daftar proyek cloud.');
  }
  return (await res.json()) as MyProjectsResponse;
}

export async function claimGuestProjects(): Promise<{ claimed: number }> {
  const res = await fetch('/api/v1/projects/claim-guest', {
    method: 'POST',
    credentials: 'include',
  });
  const data = (await res.json()) as { claimed?: number; error?: string };
  if (!res.ok) {
    throw new Error(data.error ?? 'Gagal mengklaim proyek perangkat ini.');
  }
  return { claimed: data.claimed ?? 0 };
}

export async function updateProjectVisibility(
  slug: string,
  visibility: ProjectVisibility,
  editToken?: string | null,
): Promise<ProjectVisibility> {
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  if (editToken) headers['X-Edit-Token'] = editToken;
  const res = await fetch(`/api/v1/projects/${encodeURIComponent(slug)}/visibility`, {
    method: 'PATCH',
    credentials: 'include',
    headers,
    body: JSON.stringify({ visibility }),
  });
  const data = (await res.json()) as { visibility?: ProjectVisibility; error?: string };
  if (!res.ok || !data.visibility) {
    throw new Error(data.error ?? 'Gagal mengubah visibilitas proyek.');
  }
  return data.visibility;
}

export async function deleteCloudProject(
  slug: string,
  editToken?: string | null,
): Promise<void> {
  const headers: Record<string, string> = {};
  if (editToken) headers['X-Edit-Token'] = editToken;
  const res = await fetch(`/api/v1/projects/${encodeURIComponent(slug)}`, {
    method: 'DELETE',
    credentials: 'include',
    headers,
  });
  if (!res.ok) {
    const data = (await res.json().catch(() => ({}))) as { error?: string };
    throw new Error(data.error ?? 'Gagal menghapus proyek cloud.');
  }
}

export async function fetchSharedProject(
  slug: string,
  editToken?: string | null,
): Promise<SharedProjectMeta> {
  const headers: Record<string, string> = {};
  if (editToken) headers['X-Edit-Token'] = editToken;
  const res = await fetch(`/api/v1/projects/${encodeURIComponent(slug)}`, {
    credentials: 'include',
    headers,
  });
  const data = (await res.json()) as SharedProjectMeta & { error?: string };
  if (!res.ok || !data.project) {
    throw new Error(data.error ?? 'Proyek bersama tidak ditemukan.');
  }
  return data;
}

// --- Superadmin (/admin) ---
async function adminJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, { credentials: 'include', ...init });
  const data = (await res.json().catch(() => ({}))) as T & { error?: string };
  if (!res.ok) {
    const err = new Error(data.error ?? `Permintaan gagal (${res.status}).`) as Error & { status?: number };
    err.status = res.status;
    throw err;
  }
  return data;
}

export function fetchAdminOverview(): Promise<AdminOverview> {
  return adminJson<AdminOverview>('/api/v1/admin/overview');
}

export function fetchAdminUsers(q = ''): Promise<AdminUserItem[]> {
  const qs = q.trim() ? `?q=${encodeURIComponent(q.trim())}` : '';
  return adminJson<AdminUserItem[]>(`/api/v1/admin/users${qs}`);
}

export function updateAdminUser(
  id: string,
  body: { role?: 'user' | 'superadmin'; disabled?: boolean },
): Promise<{ ok: boolean }> {
  return adminJson<{ ok: boolean }>(`/api/v1/admin/users/${encodeURIComponent(id)}`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
}

export function fetchAdminSettings(): Promise<AdminSettingsResponse> {
  return adminJson<AdminSettingsResponse>('/api/v1/admin/settings');
}

export function saveAdminSettings(
  values: Record<string, string>,
  clearKeys: string[] = [],
): Promise<AdminSettingsResponse> {
  return adminJson<AdminSettingsResponse>('/api/v1/admin/settings', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ values, clearKeys }),
  });
}

export function fetchAdminAuditLogs(limit = 100): Promise<AuditLogItem[]> {
  return adminJson<AuditLogItem[]>(`/api/v1/admin/audit-logs?limit=${limit}`);
}

// --- Fase 7: Feed Karya (/feed) & Kelas (/classes) ---
export function fetchFeedList(params: {
  q?: string;
  board?: string;
  category?: string;
  sort?: 'latest' | 'popular';
  saved?: boolean;
}): Promise<{ items: FeedPostItem[]; total: number }> {
  const qs = new URLSearchParams();
  if (params.q?.trim()) qs.set('q', params.q.trim());
  if (params.board && params.board !== 'all') qs.set('board', params.board);
  if (params.category && params.category !== 'all') qs.set('category', params.category);
  if (params.sort) qs.set('sort', params.sort);
  if (params.saved) qs.set('saved', '1');
  const qStr = qs.toString();
  return adminJson<{ items: FeedPostItem[]; total: number }>(`/api/v1/feed${qStr ? `?${qStr}` : ''}`);
}

export function fetchFeedDetail(slug: string): Promise<FeedDetailResponse> {
  return adminJson<FeedDetailResponse>(`/api/v1/feed/${encodeURIComponent(slug)}`);
}

export function publishToFeed(
  body: { slug: string; title?: string; description?: string; category?: string },
  editToken?: string | null,
): Promise<{ slug: string; updated: boolean }> {
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  if (editToken) headers['X-Edit-Token'] = editToken;
  return adminJson<{ slug: string; updated: boolean }>('/api/v1/feed', {
    method: 'POST',
    headers,
    body: JSON.stringify(body),
  });
}

export function unpublishFromFeed(slug: string, editToken?: string | null): Promise<{ ok: boolean }> {
  const headers: Record<string, string> = {};
  if (editToken) headers['X-Edit-Token'] = editToken;
  return adminJson<{ ok: boolean }>(`/api/v1/feed/${encodeURIComponent(slug)}`, {
    method: 'DELETE',
    headers,
  });
}

export function toggleFeedReaction(
  slug: string,
  kind: 'like' | 'bookmark',
): Promise<{ kind: 'like' | 'bookmark'; active: boolean; count: number }> {
  return adminJson<{ kind: 'like' | 'bookmark'; active: boolean; count: number }>(
    `/api/v1/feed/${encodeURIComponent(slug)}/react`,
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ kind }),
    },
  );
}

export function postFeedComment(
  slug: string,
  body: string,
  parentId?: number | null,
): Promise<FeedCommentItem> {
  return adminJson<FeedCommentItem>(`/api/v1/feed/${encodeURIComponent(slug)}/comments`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ body, parentId: parentId ?? null }),
  });
}

export function deleteFeedComment(
  slug: string,
  commentId: number,
): Promise<{ ok: boolean; commentsCount: number }> {
  return adminJson<{ ok: boolean; commentsCount: number }>(
    `/api/v1/feed/${encodeURIComponent(slug)}/comments/${commentId}`,
    { method: 'DELETE' },
  );
}

export function fetchClasses(): Promise<{ items: ClassSummary[] }> {
  return adminJson<{ items: ClassSummary[] }>('/api/v1/classes');
}

export function createClass(body: { name: string; description?: string }): Promise<ClassSummary> {
  return adminJson<ClassSummary>('/api/v1/classes', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
}

export function joinClassByCode(inviteCode: string): Promise<{ classId: string; name: string; alreadyMember: boolean }> {
  return adminJson<{ classId: string; name: string; alreadyMember: boolean }>('/api/v1/classes/join', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ inviteCode }),
  });
}

export function fetchClassDetail(id: string): Promise<ClassDetailResponse> {
  return adminJson<ClassDetailResponse>(`/api/v1/classes/${encodeURIComponent(id)}`);
}

export function patchClass(
  id: string,
  body: { name?: string; description?: string; regenerateCode?: boolean },
): Promise<{ id: string; name: string; description: string; inviteCode: string }> {
  return adminJson<{ id: string; name: string; description: string; inviteCode: string }>(
    `/api/v1/classes/${encodeURIComponent(id)}`,
    {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    },
  );
}

export function deleteClassById(id: string): Promise<{ ok: boolean }> {
  return adminJson<{ ok: boolean }>(`/api/v1/classes/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function addProjectToClass(
  classId: string,
  slug: string,
  note = '',
): Promise<{ ok: boolean; slug: string; title: string }> {
  return adminJson<{ ok: boolean; slug: string; title: string }>(
    `/api/v1/classes/${encodeURIComponent(classId)}/projects`,
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ slug, note }),
    },
  );
}

export function removeProjectFromClass(classId: string, slug: string): Promise<{ ok: boolean }> {
  return adminJson<{ ok: boolean }>(
    `/api/v1/classes/${encodeURIComponent(classId)}/projects/${encodeURIComponent(slug)}`,
    { method: 'DELETE' },
  );
}

export function updateClassMemberRole(
  classId: string,
  userId: string,
  role: 'teacher' | 'member',
): Promise<{ ok: boolean; role: string }> {
  return adminJson<{ ok: boolean; role: string }>(
    `/api/v1/classes/${encodeURIComponent(classId)}/members/${encodeURIComponent(userId)}`,
    {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ role }),
    },
  );
}

export function removeClassMember(classId: string, userId: string): Promise<{ ok: boolean }> {
  return adminJson<{ ok: boolean }>(
    `/api/v1/classes/${encodeURIComponent(classId)}/members/${encodeURIComponent(userId)}`,
    { method: 'DELETE' },
  );
}
