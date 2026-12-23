import type { SessionNote } from "$lib/domain";
import type { MobileClient } from "./client.svelte";
import { ComputerData } from "./computerData.svelte";

/** A note of the list: its body is only the start of the text. */
export type NotePreview = SessionNote & { tasks?: { done: number; total: number } };
type NoteList = { notes: NotePreview[]; total: number; projects: string[] };
export type NoteDraft = Pick<SessionNote, "title" | "body" | "kind" | "pinned"> & { id?: string; tags: string[]; project?: string; revision?: string };

/** The notes and saved plans of a computer, as its Notes screen lists and changes them. */
export class Notes extends ComputerData {
  private list = $state.raw<{ id: string | null; data: NoteList } | null>(null);
  loading = $state(false);
  error = $state("");
  query = $state("");
  kind = $state<"" | "note" | "plan">("");
  project = $state("");
  tag = $state("");
  private request = 0;

  constructor(client: MobileClient) { super(client, "notes"); }

  get data(): NoteList | null { return this.list && this.list.id === this.id ? this.list.data : null; }
  get filtered() { return Boolean(this.query.trim() || this.kind || this.project || this.tag); }

  /** Another computer has its own projects and tags. */
  choose(id: string) {
    this.chosen = id;
    this.project = "";
    this.tag = "";
  }

  async load() {
    const { id } = this;
    const request = ++this.request;
    this.loading = true;
    try {
      const data = await this.send<NoteList>({ type: "browse_notes", query: this.query.trim(), kind: this.kind || null, project: this.project || null });
      if (request !== this.request) return;
      this.list = { id, data };
      this.error = "";
    } catch (error) {
      if (request === this.request) this.error = this.explain(error);
    } finally {
      if (request === this.request) this.loading = false;
    }
  }

  /** The whole note. Throws what to show when it cannot be read. */
  async open(noteId: string): Promise<SessionNote> {
    try {
      return await this.send<SessionNote>({ type: "get_note", noteId });
    } catch (error) {
      throw new Error(this.explain(error));
    }
  }

  /** "conflict" when the note changed on the computer after it was read; `overwrite` saves over it all the same. */
  async save(draft: NoteDraft, overwrite = false): Promise<SessionNote | "conflict" | null> {
    try {
      const saved = await this.send<SessionNote>({
        type: "save_note",
        noteId: draft.id ?? null,
        title: draft.title,
        body: draft.body,
        kind: draft.kind,
        pinned: draft.pinned,
        tags: draft.tags,
        project: draft.id ? null : draft.project ?? "",
        expectedRevision: overwrite ? null : draft.revision ?? null,
      });
      void this.load();
      return saved;
    } catch (error) {
      if (String((error as Error).message).startsWith("note_conflict")) return "conflict";
      this.fail(error);
      return null;
    }
  }

  async remove(noteId: string): Promise<boolean> {
    try {
      await this.send({ type: "delete_note", noteId });
      void this.load();
      return true;
    } catch (error) {
      this.fail(error);
      return false;
    }
  }
}
