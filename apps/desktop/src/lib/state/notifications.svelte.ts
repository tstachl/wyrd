/**
 * The notification center feed: terminal provisioning verdicts worth
 * a person's attention, kept in memory for this session only. Read
 * and clear state resets on reload — nothing here is saved or
 * deleted anywhere, and no entry is a durable fact. Entries carry
 * the same strings the inline reports render, verbatim; the inline
 * card stays the record, the center carries the verdict.
 */

export type NotificationKind = "result-ok" | "result-failed" | "attention";

export type NotificationView = "status" | "devices" | "settings" | "drives";

export interface NotificationEntry {
    /** Opaque identity for read/clear bookkeeping, never an address. */
    id: string;
    /** Shell-clock stamp: when the shell recorded the entry, never owner state. */
    observedAtMs: number;
    kind: NotificationKind;
    /** Short verdict, e.g. "Removal refused". */
    title: string;
    /** Verbatim report line, e.g. the `describeProvisionResult` text. */
    detail: string;
    /** Drive the entry belongs to, null for app-wide entries. */
    driveDir: string | null;
    /** Where to look for the full picture. */
    view: NotificationView;
    read: boolean;
}

let nextId = 1;
/** Stored event entries, newest first. Standing states (divergence
 * and friends) are derived at render from the status snapshot and
 * never stored here. */
let entries = $state<NotificationEntry[]>([]);
/** The last cleared batch, for Undo. Replaced on every clear. */
let clearedBatch = $state<NotificationEntry[]>([]);
/** What the receipt slot shows after a clear: the count, or null. */
let clearedCount = $state<number | null>(null);

/** Cap the stored list: drop the oldest read entries first, then
 * the oldest entries, so the list never grows without bound. */
const MAX_ENTRIES = 50;

function prune(): void {
    while (entries.length > MAX_ENTRIES) {
        const readIndex = entries.findLastIndex((entry) => entry.read);
        entries.splice(readIndex === -1 ? entries.length - 1 : readIndex, 1);
    }
}

/** Record one entry. Returns its id. */
function notify(entry: Omit<NotificationEntry, "id" | "observedAtMs" | "read">): string {
    const id = `n${nextId++}`;
    entries.unshift({ ...entry, id, observedAtMs: Date.now(), read: false });
    clearedCount = null;
    clearedBatch = [];
    prune();
    return id;
}

/** Mark one entry read. Unknown ids are ignored. */
function markRead(id: string): void {
    const entry = entries.find((candidate) => candidate.id === id);
    if (entry !== undefined) entry.read = true;
}

/** Mark every stored entry read. */
function markAllRead(): void {
    for (const entry of entries) entry.read = true;
}

/** Empty the list, stashing the batch for Undo. Clearing nothing
 * answers "Nothing to clear" at the call site. */
function clearAll(): number {
    if (entries.length === 0) return 0;
    clearedBatch = entries;
    const count = entries.length;
    entries = [];
    clearedCount = count;
    return count;
}

/** Bring back exactly what the last clear took. */
function undoClear(): void {
    if (clearedBatch.length === 0) return;
    entries = clearedBatch;
    clearedBatch = [];
    clearedCount = null;
}

export const notifications = {
    get entries(): NotificationEntry[] {
        return entries;
    },
    get unreadCount(): number {
        return entries.filter((entry) => !entry.read).length;
    },
    get clearedCount(): number | null {
        return clearedCount;
    },
    notify,
    markRead,
    markAllRead,
    clearAll,
    undoClear,
};
