import {
  CatalogComponent,
  CatalogLibrary,
  CompileResult,
  KanvasProject,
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
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ board, sketch }),
  });
  const data = (await res.json()) as CompileResult;
  return data;
}

export async function createSharedProject(project: KanvasProject): Promise<{
  slug: string;
  shareUrl: string;
  editToken: string;
  updatedAt: string;
}> {
  const res = await fetch('/api/v1/projects', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(project),
  });
  const data = (await res.json()) as {
    slug?: string;
    shareUrl?: string;
    editToken?: string;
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
    updatedAt: data.updatedAt ?? new Date().toISOString(),
  };
}

export async function updateSharedProject(
  slug: string,
  project: KanvasProject,
  editToken: string,
): Promise<{ slug: string; updatedAt: string }> {
  const res = await fetch(`/api/v1/projects/${encodeURIComponent(slug)}`, {
    method: 'PUT',
    headers: {
      'Content-Type': 'application/json',
      'X-Edit-Token': editToken,
    },
    body: JSON.stringify(project),
  });
  const data = (await res.json()) as { slug?: string; updatedAt?: string; error?: string };
  if (!res.ok || !data.slug) {
    throw new Error(data.error ?? 'Gagal memperbarui proyek bersama.');
  }
  return {
    slug: data.slug,
    updatedAt: data.updatedAt ?? new Date().toISOString(),
  };
}

export async function fetchSharedProject(slug: string): Promise<SharedProjectMeta> {
  const res = await fetch(`/api/v1/projects/${encodeURIComponent(slug)}`);
  const data = (await res.json()) as SharedProjectMeta & { error?: string };
  if (!res.ok || !data.project) {
    throw new Error(data.error ?? 'Proyek bersama tidak ditemukan.');
  }
  return data;
}
