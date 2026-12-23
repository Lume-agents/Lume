<script lang="ts">
  /** A workflow's name, and how to delete it. */
  import { onMount, untrack } from "svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import Sheet from "./Sheet.svelte";
  import type { MobileClient } from "./client.svelte";
  import type { Workflows } from "./workflows.svelte";

  let { client, store, id, canDelete, onClose, onDeleted }: {
    client: MobileClient;
    store: Workflows;
    id: string;
    canDelete: boolean;
    onClose: () => void;
    onDeleted: () => void;
  } = $props();

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  let name = $state(untrack(() => store.givenName(id)));
  let sure = $state(false);
  let deleting = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onMount(() => () => clearTimeout(timer));

  async function remove() {
    clearTimeout(timer);
    if (!sure) {
      sure = true;
      timer = setTimeout(() => (sure = false), 4000);
      return;
    }
    deleting = true;
    const gone = await store.remove(id);
    deleting = sure = false;
    if (gone) onDeleted();
  }
</script>

<Sheet title={tr("Workflow", "Workflow")} closeLabel={tr("Close", "Fechar")} {onClose}>
  <form onsubmit={(event) => { event.preventDefault(); onClose(); }}>
    <label>{tr("Name on this phone", "Nome neste celular")}<input value={name} maxlength="80" enterkeyhint="done" autocomplete="off" placeholder={store.title(id)} oninput={(event) => { name = event.currentTarget.value; store.rename(id, name); }} /></label>
  </form>
  <button class:sure type="button" disabled={!canDelete || deleting} onclick={() => void remove()}><LumeIcon name="trash" size={18} />{deleting ? tr("Deleting…", "Excluindo…") : sure ? tr("Tap again to delete", "Toque de novo para excluir") : tr("Delete workflow", "Excluir workflow")}</button>
  <p>{canDelete ? tr("The chats stay as they are.", "Os chats continuam como estão.") : tr("It cannot be deleted while it runs or while prompts are off.", "Não dá para excluir durante a execução ou com os prompts desligados.")}</p>
</Sheet>

<style>
  label { display: grid; gap: 8px; color: var(--workspace-muted); font-size: 13.5px; font-weight: 640; }
  input { width: 100%; height: 50px; padding: 0 15px; border: 1px solid var(--workspace-line); border-radius: 15px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 16px; }
  button { width: 100%; min-height: 52px; margin-top: 18px; display: flex; align-items: center; justify-content: center; gap: 10px; border: 1px solid var(--workspace-line); border-radius: 16px; color: #d76e66; background: transparent; font-size: 15.5px; font-weight: 700; }
  button.sure { border-color: transparent; color: #fff; background: #bd4f47; }
  button:disabled { opacity: .5; }
  p { margin: 10px 4px 0; color: var(--workspace-muted); font-size: 13px; line-height: 1.45; text-align: center; }
</style>
