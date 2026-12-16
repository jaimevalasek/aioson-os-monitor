import { cancelAiCatalog, listAiModels, type AiModel, type ModelProvider } from './api';

export const MODEL_PROVIDERS = { claude: 'Claude Code', codex: 'Codex' } as const;
type CatalogStatus = 'loading' | 'ready' | 'notInstalled' | 'timeout' | 'access' | 'empty' | 'failed';

export interface Catalog {
  models: AiModel[];
  status: CatalogStatus;
}

export function createCatalogLoader(update: (provider: ModelProvider, result: Catalog) => void) {
  const requests = new Map<ModelProvider, string>();
  const previous = new Map<ModelProvider, AiModel[]>();

  async function load(provider: ModelProvider) {
    const requestId = crypto.randomUUID();
    requests.set(provider, requestId);
    const models = previous.get(provider) ?? [];
    update(provider, { models, status: 'loading' });
    try {
      const entries = await listAiModels(provider, requestId);
      if (requests.get(provider) !== requestId) return;
      if (entries.length) {
        previous.set(provider, entries);
        update(provider, { models: entries, status: 'ready' });
      } else {
        update(provider, { models, status: 'empty' });
      }
    } catch (error) {
      if (requests.get(provider) !== requestId) return;
      const status = error === 'access' || error === 'notInstalled' || error === 'timeout' || error === 'empty' ? error : 'failed';
      update(provider, { models, status });
    } finally {
      if (requests.get(provider) === requestId) requests.delete(provider);
    }
  }

  function refresh() {
    void load('claude');
    void load('codex');
  }

  function cancel() {
    for (const [provider, id] of requests) {
      void cancelAiCatalog(provider, id).catch(() => undefined);
    }
    requests.clear();
  }

  return { load, refresh, cancel };
}

export function changeModel(current: string | null, model: AiModel | undefined) {
  const compatible = current !== null && model?.efforts.includes(current);
  return {
    choice: { model: model?.id ?? null, effort: compatible ? current : null },
    reset: current !== null && !compatible,
  };
}

export function pasteSeconds(event: ClipboardEvent) {
  const input = event.target;
  if (!(input instanceof HTMLInputElement) || !event.clipboardData) return;
  event.preventDefault();
  const digits = event.clipboardData.getData('text').replace(/\D/g, '');
  input.setRangeText(digits, input.selectionStart ?? 0, input.selectionEnd ?? 0, 'end');
  input.dispatchEvent(new Event('input', { bubbles: true }));
}
