export type ThemeMode = 'dark' | 'light';
export type MobileTab = 'canvas' | 'components' | 'code' | 'output';

export type ComponentCategory = 'board' | 'basic' | 'output' | 'sensor';

export interface CatalogPin {
  name: string;
  label: string;
  x: number;
  y: number;
  kind: string;
  num: number;
  gpio: number;
  side: string;
}

export interface CatalogComponent {
  index: number;
  id: string;
  category: ComponentCategory;
  name: { id: string; en: string };
  subtitle: { id: string; en: string };
  width: number;
  height: number;
  scale: number;
  pinCount: number;
  pins: CatalogPin[];
}

export interface CatalogLibrary {
  cliName: string;
  headerName: string;
  description: string;
  zipUrl: string | null;
  isBuiltIn: boolean;
}

export interface PlacedComponent {
  uid: string;
  typeId: string;
  x: number;
  y: number;
  rotation: number; // 0 | 90 | 180 | 270
  props: Record<string, string | number | boolean>;
}

export interface WireEndpoint {
  uid: string;
  pin: string;
}

export interface Wire {
  id: string;
  from: WireEndpoint;
  to: WireEndpoint;
  color: string;
  waypoints: Array<{ x: number; y: number }>;
}

export interface KanvasProject {
  schemaVersion: 1;
  id: string;
  title: string;
  board: 'arduino:avr:uno' | 'arduino:avr:nano' | 'arduino:avr:mega';
  sketch: string;
  libraries: string[];
  circuit: {
    viewport: { x: number; y: number; zoom: number };
    components: PlacedComponent[];
    wires: Wire[];
  };
  updatedAt: string;
}

export interface CompileResult {
  ok: boolean;
  board: string;
  hex: string | null;
  hexBase64: string | null;
  binBase64: string | null;
  stdout: string;
  stderr: string;
  durationMs: number;
  error: string | null;
}

export type ProjectVisibility = 'private' | 'unlisted' | 'public';

export interface SharedProjectMeta {
  slug: string;
  title: string;
  board: string;
  views: number;
  visibility?: ProjectVisibility;
  isOwner?: boolean;
  canEdit?: boolean;
  ownerKind?: 'account' | 'guest-device';
  ownerName?: string | null;
  createdAt: string;
  updatedAt: string;
  project: KanvasProject;
}

export interface ProjectSummary {
  slug: string;
  title: string;
  board: string;
  visibility: ProjectVisibility;
  views: number;
  ownerKind: 'account' | 'guest-device';
  updatedAt: string;
}

export interface MyProjectsResponse {
  isolationMode: string;
  accountProjects: ProjectSummary[];
  guestProjects: ProjectSummary[];
}

export interface AuthUser {
  id: string;
  email: string;
  name: string;
  avatarUrl: string | null;
  provider: string;
  role: 'user' | 'superadmin';
}

export interface AuthMeResponse {
  user: AuthUser | null;
  hasGuestSession: boolean;
  guestProjectCount: number;
  oauthProviders: {
    google: boolean;
    github: boolean;
  };
  flags: {
    compilerEnabled: boolean;
    publicShareEnabled: boolean;
    guestProjectsEnabled: boolean;
  };
  announcementBanner: string;
  isolationMode: string;
}

export interface AdminOverview {
  totalUsers: number;
  activeSessions: number;
  totalProjects: number;
  privateProjects: number;
  unlistedProjects: number;
  publicProjects: number;
  guestProjects: number;
  totalViews: number;
  totalAuditLogs: number;
  oauthGoogleReady: boolean;
  oauthGithubReady: boolean;
  masterKeyConfigured: boolean;
}

export interface AdminUserItem {
  id: string;
  email: string;
  name: string;
  avatarUrl: string | null;
  provider: string;
  role: 'user' | 'superadmin';
  disabled: boolean;
  projectCount: number;
  createdAt: string;
  lastLoginAt: string;
}

export interface AdminSettingItem {
  key: string;
  label: string;
  category: string;
  isSecret: boolean;
  value: string | null;
  hasValue: boolean;
  masked: string;
  updatedBy: string | null;
  updatedAt: string | null;
}

export interface AdminSettingsResponse {
  masterKeyConfigured: boolean;
  items: AdminSettingItem[];
}

export interface AuditLogItem {
  id: number;
  actorId: string | null;
  actorEmail: string | null;
  action: string;
  target: string | null;
  detail: string | null;
  ip: string | null;
  createdAt: string;
}

export interface LedSimState {
  brightness: number;
  currentMa: number;
  r?: number;
  g?: number;
  b?: number;
}

export interface LcdOutput {
  lines: [string, string];
  backlight: boolean;
}

export interface OledOutput {
  on: boolean;
  inverted: boolean;
  fbBase64: string;
}

export interface SimSnapshot {
  simTimeMs: number;
  cycles: number;
  serialOut: string;
  baudRate: number;
  pin13High: boolean;
  ledStates: Record<string, LedSimState>;
  pinVoltages: Record<string, number>;
  buzzerActive: Record<string, boolean>;
  trafficLights?: Record<string, [number, number, number]>;
  motorSpeeds?: Record<string, number>;
  relayStates?: Record<string, boolean>;
  multimeterVolts?: Record<string, number>;
  servoAngles?: Record<string, number>;
  lcdDisplays?: Record<string, LcdOutput>;
  oledDisplays?: Record<string, OledOutput>;
  warnings: string[];
  hitBreakpoint?: number | null;
}

export interface LogicEvent {
  cyc: number;
  mask: number;
}

export interface ProtoEvent {
  cyc: number;
  bus: 'I2C' | 'SPI' | 'UART';
  summary: string;
}

export interface LogicTraceBatch {
  events: LogicEvent[];
  proto: ProtoEvent[];
  currentMask: number;
  cycles: number;
}

export interface DebugState {
  pcBytes: number;
  pcWords: number;
  opcode: number;
  mnemonic: string;
  sp: number;
  sreg: number;
  regs: number[];
  cycles: number;
  simTimeMs: number;
  halted: boolean;
  hitBreakpoint: number | null;
  breakpoints: number[];
}

// --- Fase 7: Feed Karya & Kelas / Komunitas ---

export type FeedCategory =
  | 'umum'
  | 'sensor'
  | 'otomasi'
  | 'display'
  | 'robotik'
  | 'pembelajaran';

export interface FeedBomEntry {
  typeId: string;
  qty: number;
}

export interface FeedThumbData {
  vb?: [number, number, number, number];
  comps?: Array<{ t: string; x: number; y: number; w: number; h: number }>;
  wires?: Array<{ x1: number; y1: number; x2: number; y2: number; c: string }>;
}

export interface FeedPostItem {
  slug: string;
  title: string;
  description: string;
  category: FeedCategory | string;
  board: string;
  authorName: string;
  bom: FeedBomEntry[];
  thumb: FeedThumbData;
  componentCount: number;
  wireCount: number;
  views: number;
  likesCount: number;
  bookmarksCount: number;
  commentsCount: number;
  likedByMe: boolean;
  bookmarkedByMe: boolean;
  canEdit: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface FeedCommentItem {
  id: number;
  postSlug: string;
  parentId: number | null;
  userId: string;
  authorName: string;
  body: string;
  canDelete: boolean;
  createdAt: string;
}

export interface FeedDetailResponse {
  post: FeedPostItem;
  comments: FeedCommentItem[];
}

export type ClassRole = 'owner' | 'teacher' | 'member';

export interface ClassSummary {
  id: string;
  name: string;
  description: string;
  inviteCode: string | null;
  role: ClassRole;
  memberCount: number;
  projectCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface ClassMemberItem {
  userId: string;
  name: string;
  email: string;
  role: ClassRole;
  joinedAt: string;
}

export interface ClassProjectItem {
  id: number;
  projectSlug: string;
  title: string;
  board: string;
  note: string;
  addedBy: string;
  addedByName: string;
  canRemove: boolean;
  createdAt: string;
}

export interface ClassDetailResponse {
  class: ClassSummary;
  members: ClassMemberItem[];
  projects: ClassProjectItem[];
}
