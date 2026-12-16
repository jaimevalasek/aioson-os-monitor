// Fronteira com o backend Rust: comandos `#[tauri::command]` e eventos emitidos pelo monitor.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { DiskState } from './format';
import type { LanguageOption } from './i18n.svelte';

export interface DiskStatus {
  drive: string;
  freeBytes: number;
  totalBytes: number;
  state: DiskState;
  readAtMs: number;
  warningGb: number;
  criticalGb: number;
  intervalSecs: number;
}

export type AiProvider = 'claude' | 'codex' | 'none';
export type ModelProvider = Exclude<AiProvider, 'none'>;
export interface AiModel {
  id: string;
  name: string;
  efforts: string[];
}
export type ModelPreference = { model: string | null; effort: string | null };
export type AiModels = Record<ModelProvider, ModelPreference>;
export type Theme = 'dark' | 'light';

export interface Settings {
  version: number;
  warningGb: number;
  criticalGb: number;
  readIntervalSecs: number;
  aiProvider: AiProvider;
  aiModels?: AiModels;
  aiFallback: boolean;
  aiTimeoutSecs: number;
  quarantineDir: string;
  quarantineRetentionDays: number;
  activeProjectDays: number;
  scanRoots: string[];
  protectedPaths: string[];
  startWithWindows: boolean;
  theme: Theme;
  /** Idioma escolhido em Configurações; `null` segue o Windows. */
  language?: string | null;
}

/** Campos que "Salvar configurações" grava; raízes, caminhos protegidos, tema e idioma gravam na hora. */
export type SettingsDraft = Omit<Settings, 'version' | 'scanRoots' | 'protectedPaths' | 'theme' | 'language'>;

export interface BuiltinProtection {
  path: string;
  why: string;
}

export interface SettingsView {
  settings: Settings;
  /** Aviso quando o arquivo de configurações não pôde ser lido ou tinha valores fora da faixa. */
  warning: string | null;
  dataDir: string;
  /** Valores de "Voltar aos padrões". */
  defaults: Settings;
  defaultRoot: string;
  builtinProtections: BuiltinProtection[];
  /** O idioma em uso (escolha gravada ou o do Windows) e os idiomas embutidos (AC-app-i18n-03). */
  language?: string;
  languages?: LanguageOption[];
}

/** Recusa do "Salvar configurações": a mensagem e o erro de cada campo. */
export interface SaveSettingsError {
  message: string;
  fields: { field: string; message: string }[];
}

export type Category = 'regenerable' | 'uncertain' | 'protected' | 'special';

export interface ProjectInfo {
  root: string;
  name: string;
  lastCommitMs: number | null;
  lastChangeMs: number | null;
  isActive: boolean;
}

export type Risk = 'low' | 'medium' | 'high';
export type AiRecommendation = 'delete' | 'quarantine' | 'keep';

/** Revisão da IA de um item, já com a RULE-02 (a IA só rebaixa). */
export interface AiReview {
  provider: AiProvider;
  risk: Risk;
  explanation: string;
  regenerable: boolean;
  regenCost: string;
  /** O que a IA recomendou. */
  suggested: AiRecommendation;
  /** O que vale depois da regra. */
  applied: AiRecommendation;
}

/** `pending`: "IA analisando"; `unavailable`: "Revisão por IA indisponível"; `off`: "Sem IA". */
export type AiStatus = 'pending' | 'done' | 'unavailable' | 'off';

export interface AiReviewState {
  status: AiStatus;
  provider: AiProvider | null;
  reason: string | null;
  durationMs: number | null;
  sentCount: number;
  reviewedCount: number;
  /** Itens que não couberam no limite por chamada (ficam com o texto da regra). */
  notSentCount: number;
}

/** "Chamada que o app faz" em Configurações. */
export interface AiCall {
  provider: ModelProvider;
  blocked: 'explicitRequired' | 'missing' | null;
  command: string | null;
}

export interface Candidate {
  id: string;
  rule: string;
  /** Categoria em vigor (`protected` quando algum caminho protege o item). */
  category: Category;
  ruleCategory: Category;
  path: string;
  label: string | null;
  entryCount: number;
  sizeBytes: number;
  totalBytes: number | null;
  newestMs: number | null;
  olderThanDays: number | null;
  project: ProjectInfo | null;
  isActive: boolean;
  protection: string | null;
  /** Protegido só por caminho do usuário (removível); as proteções embutidas não saem. */
  isUserProtected: boolean;
  isRecommended: boolean;
  residue?: { verified: boolean; cutoffMs: number } | null;
  unreadCount: number;
  via: string | null;
  /** Revisão da IA; `null` sem IA, antes da resposta ou fora do limite por chamada. */
  review: AiReview | null;
}

export interface RuleInfo {
  id: string;
  category: Category;
  sourceKey: string;
  sourceLabel: string;
  explanation: string;
  regenCost: string;
  action: string;
  via: string | null;
}

export interface UnreadLocation {
  path: string;
  reason: string;
}

export interface DockerDisk {
  path: string;
  sizeBytes: number;
}

/** O que pediu a análise ("Analisar agora", aviso ou crítico). */
export type ScanTrigger = 'manual' | 'warning' | 'critical';

export interface ScanReport {
  startedAtMs: number;
  trigger: ScanTrigger;
  durationMs: number;
  roots: string[];
  candidates: Candidate[];
  unread: UnreadLocation[];
  dockerDisk: DockerDisk | null;
  rules: RuleInfo[];
  activeProjectDays: number;
  ai: AiReviewState;
}

export interface ScanProgress {
  percent: number;
  current: string;
  log: string[];
}

export interface ScanSnapshot {
  status: 'idle' | 'scanning';
  progress: ScanProgress | null;
  report: ScanReport | null;
  error: string | null;
}

export type ItemAction = 'delete' | 'elevated' | 'command' | 'quarantine';
export type ItemStatus = 'waiting' | 'running' | 'done' | 'skipped' | 'failed' | 'notProcessed';
export type ItemStep = 'revalidating' | 'deleting' | 'command' | 'elevating' | 'copying' | 'verifying' | 'deletingSource';
export type BatchStatus = 'running' | 'done' | 'cancelled' | 'interrupted';

/** Um item do lote, como o modal, a execução e o Histórico o mostram. */
export interface BatchItemView {
  candidateId: string;
  rule: string;
  category: Category;
  action: ItemAction;
  path: string;
  label: string | null;
  estimatedBytes: number;
  /** Espaço que o C: ganhou durante o item (medido antes e depois). */
  freedBytes: number | null;
  status: ItemStatus;
  step: ItemStep | null;
  reason: string | null;
  via: string | null;
  commandLine: string | null;
  /** A IA rebaixou o item de apagar de vez para a quarentena. */
  demotedByAi: boolean;
}

/** Quem criou o lote: a confirmação do dono ou a limpeza automática do regenerável. */
export type BatchOrigin = 'manual' | 'automatic';

export interface BatchView {
  id: string;
  /** Lotes antigos do Histórico, sem origem, contam como manuais. */
  origin?: BatchOrigin;
  status: BatchStatus;
  trigger: ScanTrigger;
  confirmedAtMs: number;
  finishedAtMs: number | null;
  freeBeforeBytes: number | null;
  freeAfterBytes: number | null;
  /** Espaço liberado no C:, medido antes e depois do lote. */
  freedBytes: number;
  /** Total enviado à quarentena. */
  quarantinedBytes: number;
  cancelRequested: boolean;
  items: BatchItemView[];
  /** Quando o app fechou no meio do lote. */
  interruptedAtMs: number | null;
  /** O que foi feito, ao reabrir, com o item que estava em andamento. */
  recovery: string | null;
}

/** O lote como o modal de confirmação o mostra. */
export interface BatchProposal {
  id: string;
  reportStartedAtMs: number;
  items: BatchItemView[];
  totalBytes: number;
  deleteCount: number;
  deleteBytes: number;
  quarantineCount: number;
  quarantineBytes: number;
  /** Destino e retenção que valem para este lote e a data de saída prevista. */
  quarantineDir: string;
  quarantineRetentionDays: number;
  quarantineExpiresAtMs: number;
  /** Por que os itens incertos serão pulados (destino indisponível ou sem espaço). */
  quarantineNote: string | null;
}

/** Item preso por falha (`held`) nunca expira. */
export type QuarantineState = 'active' | 'held';

export interface QuarantineItem {
  id: string;
  batchId: string;
  rule: string;
  /** Caminho original. */
  path: string;
  label: string | null;
  /** Pasta da quarentena fixada na confirmação do lote. */
  root: string;
  sizeBytes: number;
  movedAtMs: number;
  /** Data fixada na confirmação do lote. */
  expiresAtMs: number;
  state: QuarantineState;
  note: string | null;
  /** Caminhos originais que já existiam ao restaurar (ficaram na quarentena). */
  conflicts: string[];
  /** O drive do destino deste item está acessível. */
  isAvailable: boolean;
}

export interface QuarantineView {
  /** Pasta das configurações atuais (lotes novos). */
  dir: string;
  retentionDays: number;
  items: QuarantineItem[];
  /** Drive inacessível: restaurar e expirar ficam pausados. */
  unavailableDrive: string | null;
  /** Por que restaurar e apagar estão desabilitados agora. */
  blocked: string | null;
}

export interface RestoreReport {
  path: string;
  restoredFiles: number;
  restoredBytes: number;
  conflicts: string[];
  failures: string[];
  isComplete: boolean;
}

export interface RestoreResult {
  report: RestoreReport;
  quarantine: QuarantineView;
}

export type QuarantineEventKind = 'restored' | 'partlyRestored' | 'purged' | 'expired';

/** Uma saída da quarentena no Histórico. */
export interface QuarantineEvent {
  atMs: number;
  kind: QuarantineEventKind;
  recordId: string;
  batchId: string;
  rule: string;
  path: string;
  label: string | null;
  sizeBytes: number;
  conflicts: number;
  expiresAtMs: number;
}

export function getDiskStatus(): Promise<DiskStatus> {
  return invoke<DiskStatus>('get_disk_status');
}

export function getSettings(): Promise<SettingsView> {
  return invoke<SettingsView>('get_settings');
}

/** "Salvar configurações": grava e aplica sem reiniciar; recusa com `SaveSettingsError`. */
export function saveSettings(draft: SettingsDraft): Promise<SettingsView> {
  return invoke<SettingsView>('save_settings', { draft });
}

/** Ao sair do campo da quarentena: o drive existe; devolve os bytes livres nele. */
export function checkQuarantineDir(path: string): Promise<number> {
  return invoke<number>('check_quarantine_dir', { path });
}

export function setTheme(theme: Theme): Promise<SettingsView> {
  return invoke<SettingsView>('set_theme', { theme });
}

/** "Idioma": grava e troca todas as janelas e a bandeja na hora (AC-app-i18n-04). */
export function setLanguage(language: string): Promise<SettingsView> {
  return invoke<SettingsView>('set_language', { language });
}

export function addScanRoot(path: string): Promise<SettingsView> {
  return invoke<SettingsView>('add_scan_root', { path });
}

export function removeScanRoot(path: string): Promise<SettingsView> {
  return invoke<SettingsView>('remove_scan_root', { path });
}

export function addProtectedPath(path: string): Promise<SettingsView> {
  return invoke<SettingsView>('add_protected_path', { path });
}

/** "Remover proteção" confirmado no modal. */
export function removeProtectedPath(path: string): Promise<SettingsView> {
  return invoke<SettingsView>('remove_protected_path', { path });
}

/** Configurações mudaram (nesta janela, em outra ou pelo "Ignorar sempre"). */
export function onSettingsUpdated(handler: (view: SettingsView) => void): Promise<UnlistenFn> {
  return listen<SettingsView>('settings-updated', (event) => handler(event.payload));
}

/** Mostra a janela principal (e fecha o popover da bandeja); com `route`, navega até ela. */
export function openMainWindow(route?: string): Promise<void> {
  return invoke<void>('open_main_window', { route: route ?? null });
}

export function onDiskStatus(handler: (status: DiskStatus) => void): Promise<UnlistenFn> {
  return listen<DiskStatus>('disk-status', (event) => handler(event.payload));
}

export function onDiskStatusError(handler: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>('disk-status-error', (event) => handler(event.payload));
}

/** "Analisar agora": devolve o estado "varrendo"; o fim chega por `onScanFinished`. */
export function startScan(): Promise<ScanSnapshot> {
  return invoke<ScanSnapshot>('start_scan');
}

export function getScanSnapshot(): Promise<ScanSnapshot> {
  return invoke<ScanSnapshot>('get_scan_snapshot');
}

/** "Tentar de novo" na revisão por IA: o "IA analisando" e a resposta chegam por `onAiReviewUpdated`. */
export function retryAiReview(reportStartedAtMs: number): Promise<void> {
  return invoke<void>('retry_ai_review', { reportStartedAtMs });
}

/** O argv real de cada provedor, para "chamada que o app faz". */
export function getAiCalls(provider: AiProvider, fallback: boolean, models: AiModels): Promise<AiCall[]> {
  return invoke<AiCall[]>('get_ai_calls', { provider, fallback, models });
}

export function listAiModels(provider: ModelProvider, requestId: string): Promise<AiModel[]> {
  return invoke<AiModel[]>('list_ai_models', { provider, requestId });
}

export function cancelAiCatalog(provider: ModelProvider, requestId: string): Promise<void> {
  return invoke<void>('cancel_ai_catalog', { provider, requestId });
}

/** A resposta da IA (ou a falha) chegou para a lista `report.startedAtMs`. */
export function onAiReviewUpdated(handler: (report: ScanReport) => void): Promise<UnlistenFn> {
  return listen<{ report: ScanReport }>('ai-review-updated', (event) => handler(event.payload.report));
}

/** "Ignorar sempre": o caminho do item vira caminho protegido. */
export function protectCandidate(id: string): Promise<ScanSnapshot> {
  return invoke<ScanSnapshot>('protect_candidate', { id });
}

/** "Desfazer" do "Ignorar sempre". */
export function unprotectCandidate(id: string): Promise<ScanSnapshot> {
  return invoke<ScanSnapshot>('unprotect_candidate', { id });
}

/** "Revisar e confirmar": o lote dos itens marcados, montado pelo backend a partir da lista mostrada. */
export function prepareBatch(reportStartedAtMs: number, ids: string[]): Promise<BatchProposal> {
  return invoke<BatchProposal>('prepare_batch', { reportStartedAtMs, ids });
}

/** "Cancelar" ou Esc no modal do lote: a proposta deixa de valer. */
export function discardBatchProposal(proposalId: string): Promise<void> {
  return invoke<void>('discard_batch_proposal', { proposalId });
}

/** "Limpar X GB": executa só o lote mostrado; o progresso chega por `onBatchProgress`. */
export function confirmBatch(proposalId: string): Promise<BatchView> {
  return invoke<BatchView>('confirm_batch', { proposalId });
}

/** "Cancelar" na execução: termina o item atual e para. */
export function cancelBatch(): Promise<BatchView> {
  return invoke<BatchView>('cancel_batch');
}

export function getBatchView(): Promise<BatchView | null> {
  return invoke<BatchView | null>('get_batch_view');
}

/** Lotes do Histórico, do mais recente ao mais antigo. */
export function getHistory(): Promise<BatchView[]> {
  return invoke<BatchView[]>('get_history');
}

/** Saídas da quarentena (restaurar, apagar agora, expirar), da mais recente à mais antiga. */
export function getQuarantineLog(): Promise<QuarantineEvent[]> {
  return invoke<QuarantineEvent[]>('get_quarantine_log');
}

export function getQuarantine(): Promise<QuarantineView> {
  return invoke<QuarantineView>('get_quarantine');
}

/** "Restaurar" confirmado no modal: devolve o item sem sobrescrever o que já existe. */
export function restoreQuarantineItem(id: string): Promise<RestoreResult> {
  return invoke<RestoreResult>('restore_quarantine_item', { id });
}

/** "Apagar agora" confirmado no modal: o item sai do destino. */
export function purgeQuarantineItem(id: string): Promise<QuarantineView> {
  return invoke<QuarantineView>('purge_quarantine_item', { id });
}

export function onQuarantineUpdated(handler: (view: QuarantineView) => void): Promise<UnlistenFn> {
  return listen<QuarantineView>('quarantine-updated', (event) => handler(event.payload));
}

export function onBatchProgress(handler: (view: BatchView) => void): Promise<UnlistenFn> {
  return listen<BatchView>('batch-progress', (event) => handler(event.payload));
}

export function onBatchFinished(handler: (view: BatchView) => void): Promise<UnlistenFn> {
  return listen<BatchView>('batch-finished', (event) => handler(event.payload));
}

/** O mesmo relatório com itens a menos (depois de um lote) ou proteção recalculada. */
export function onScanUpdated(handler: (snapshot: ScanSnapshot) => void): Promise<UnlistenFn> {
  return listen<ScanSnapshot>('scan-updated', (event) => handler(event.payload));
}

export function onScanProgress(handler: (progress: ScanProgress) => void): Promise<UnlistenFn> {
  return listen<ScanProgress>('scan-progress', (event) => handler(event.payload));
}

export function onScanFinished(handler: (snapshot: ScanSnapshot) => void): Promise<UnlistenFn> {
  return listen<ScanSnapshot>('scan-finished', (event) => handler(event.payload));
}

export function onNavigate(handler: (route: string) => void): Promise<UnlistenFn> {
  return listen<{ route: string }>('navigate', (event) => handler(event.payload.route));
}

export type DockerEngineState = 'running' | 'stopped' | 'starting' | 'notInstalled' | 'unreachable';
export type PruneOptionId = 'build-cache' | 'dangling-images' | 'unused-images' | 'stopped-containers' | 'anonymous-volumes';

export interface DockerUsageLine {
  sizeBytes: number;
  reclaimableBytes: number;
  count: number;
  active: number;
}

/** Uso real dentro do disco virtual, pelas contas do `docker system df`. */
export interface DockerUsage {
  images: DockerUsageLine;
  buildCache: DockerUsageLine;
  containers: DockerUsageLine;
  volumes: DockerUsageLine;
}

/** Uma opção do modal do prune (AC-39). */
export interface PruneOptionView {
  id: PruneOptionId;
  label: string;
  hint: string;
  estimatedBytes: number;
  /** Marcada quando o modal abre. */
  isDefault: boolean;
  warning: string | null;
  command: string;
}

export interface DockerContext {
  name: string;
  endpoint: string;
}

export interface DockerDiskView {
  path: string;
  sizeBytes: number | null;
  isOnC: boolean;
  source: 'settings' | 'registry' | 'default';
}

export interface WslDistro {
  name: string;
  vhdPath: string;
  sizeBytes: number | null;
  isOnC: boolean;
  isRunning: boolean;
  isDocker: boolean;
  moveHint: string | null;
}

export interface PruneStep {
  command: string;
  error: string | null;
}

/** Etapa 1: espaço liberado dentro do disco virtual (o C: ainda não mudou). */
export interface PruneResult {
  freedBytes: number | null;
  steps: PruneStep[];
  diskBytes: number | null;
  finishedAtMs: number;
}

export type CompactionStatus = 'done' | 'failed' | 'refused' | 'recovered';

/** Etapa 3: tamanho do arquivo antes e depois, e se o disco ficou desanexado. */
export interface CompactionResult {
  path: string;
  status: CompactionStatus;
  beforeBytes: number | null;
  afterBytes: number | null;
  method: 'optimizeVhd' | 'diskpart' | null;
  isDetached: boolean;
  error: string | null;
  startedAtMs: number;
  finishedAtMs: number;
}

export type DockerTask = 'pruning' | 'stopping' | 'compacting' | 'starting';

/** Tela Docker (AC-38): o estado lido agora e o que esta sessão já fez. */
export interface DockerStatus {
  engine: DockerEngineState;
  engineNote: string | null;
  desktopVersion: string | null;
  /** Abaixo da 4.98.0: o guia pede para atualizar antes de mover (AC-43). */
  moveNeedsUpdate: boolean;
  context: DockerContext | null;
  pruneBlocked: string | null;
  disk: DockerDiskView | null;
  usage: DockerUsage | null;
  pruneOptions: PruneOptionView[];
  pairWarning: string;
  runningContainers: string[];
  distros: WslDistro[];
  runningDistros: string[];
  compactBlocked: string | null;
  readAtMs: number;
  task: DockerTask | null;
  lastPrune: PruneResult | null;
  lastCompaction: CompactionResult | null;
}

/** `fresh`: lê tudo agora (tela Docker); sem ele, aceita a leitura do último minuto (Painel). */
export function getDockerStatus(fresh: boolean): Promise<DockerStatus> {
  return invoke<DockerStatus>('get_docker_status', { fresh });
}

/** Etapa 1 confirmada no modal do prune. */
export function pruneDocker(options: PruneOptionId[]): Promise<DockerStatus> {
  return invoke<DockerStatus>('prune_docker', { options });
}

/** Etapa 2 confirmada no modal "Parar o Docker e o WSL agora?". */
export function stopDocker(): Promise<DockerStatus> {
  return invoke<DockerStatus>('stop_docker');
}

/** Etapa 3 confirmada no modal da compactação: pede o UAC; a recusa volta no `lastCompaction`. */
export function compactDockerDisk(isPluggedInConfirmed: boolean): Promise<DockerStatus> {
  return invoke<DockerStatus>('compact_docker_disk', { isPluggedInConfirmed });
}

/** Etapa 4, ou iniciar o Docker parado para o prune. */
export function startDocker(): Promise<DockerStatus> {
  return invoke<DockerStatus>('start_docker');
}

export function openDockerDesktop(): Promise<void> {
  return invoke<void>('open_docker_desktop');
}

/** "Abrir Gerenciador de Tarefas" in "fora do Play": the full process list, in Windows' own tool. */
export function openTaskManager(): Promise<void> {
  return invoke<void>('open_task_manager');
}

/** Uma etapa do Docker começou ou terminou (nesta janela ou noutra). */
export function onDockerUpdated(handler: () => void): Promise<UnlistenFn> {
  return listen('docker-updated', () => handler());
}

/** Tour de primeira abertura (AC-47): a marca fica na pasta de dados do app. */
export function getTourDone(): Promise<boolean> {
  return invoke<boolean>('get_tour_done');
}

export function markTourDone(): Promise<void> {
  return invoke<void>('mark_tour_done');
}

export type ChatScope = 'review' | 'health';
export interface ChatAnswer {
  answer: string;
  provider: ModelProvider;
  preference: ModelPreference;
  fallback: string | null;
  total: number;
  covered: number;
  readAt: number | null;
  findings: Array<{
    id: string;
    token: string;
    reason: string;
    destination: 'keep' | 'delete' | 'quarantine';
    why: string;
    signals: { active: boolean; usage_known: boolean; changed: boolean; manifest: boolean; locked_by: string | null; lockfile: string | null; shared: boolean; rotated: boolean };
  }>;
  trace: Array<{
    round: number; op: string; count: number; split: [number, number] | null;
    available: boolean; tokens: string[];
    pressure: { readAt: number; sample: { physicalPct: number; commitPct: number } | null } | null;
  }>;
}

export function askMonitor(question: { scope: ChatScope; requestId: number; revision: number; stamp: number | null; ids: string[]; text: string }) {
  return invoke<ChatAnswer>('ask_monitor', { question });
}
export function cancelMonitor(scope: ChatScope, requestId: number) {
  return invoke<void>('cancel_monitor', { scope, requestId });
}
export function clearMonitor(scope: ChatScope) {
  return invoke<void>('clear_monitor', { scope });
}
export function checkComparison(requestId: number, revision: number, stamp: number, undo: boolean) {
  return invoke<string[]>('check_comparison', { requestId, revision, stamp, undo });
}
