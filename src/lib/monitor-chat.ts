import type { Candidate, ChatAnswer, ChatScope, ModelPreference, ModelProvider } from './api';
import { isSelectable, PROVIDER_NAME } from './review';
import { t } from './i18n.svelte';

export function selectedContext(list: Candidate[], selected: ReadonlySet<string>) {
  const items = list.filter(c => selected.has(c.id) && isSelectable(c));
  return { items, excluded: selected.size - items.length };
}

export function modelLabel(provider: ModelProvider, choice?: ModelPreference) {
  const effort = choice?.effort ?? (provider === 'claude' && !choice?.model ? 'low' : t('chat.defaultEffort'));
  return [PROVIDER_NAME[provider], choice?.model ?? t('chat.defaultModel'), effort].join(' · ');
}

export interface ChatTurn {
  requestId: number;
  stamp: number | null;
  reviewVersion: number;
  question: string;
  result: ChatAnswer;
  revision: number;
  names: Record<string, string>;
}

let sequence = 0;
export class Conversation {
  turns: ChatTurn[] = [];
  revision = 0;
  private context = '';
  private active: number | null = null;
  sync(key: string) {
    if (key === this.context) return null;
    this.context = key;
    this.revision++;
    return this.cancel();
  }
  begin(text: string) {
    if (this.active !== null || !text.trim() || text.length > 360) return null;
    this.active = ++sequence;
    return this.active;
  }
  cancel() {
    const previous = this.active;
    this.active = null;
    return previous;
  }
  finish(id: number) {
    if (this.active !== id) return false;
    this.cancel();
    return true;
  }
}

export const conversations: Record<ChatScope, Conversation> = { review: new Conversation(), health: new Conversation() };
