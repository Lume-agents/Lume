<script module lang="ts">
  export type LumeIconName =
    | "arrow-down"
    | "attachment"
    | "bolt"
    | "bolt-filled"
    | "check"
    | "chevron-down"
    | "close"
    | "download"
    | "columns"
    | "copy"
    | "diff"
    | "file"
    | "folder"
    | "image"
    | "inspector"
    | "layout"
    | "mode-default"
    | "mode-plan"
    | "note"
    | "bookmark"
    | "maximize"
    | "orb"
    | "restore"
    | "save"
    | "search"
    | "send"
    | "sources"
    | "fork"
    | "settings"
    | "shield"
    | "goal"
    | "task-list"
    | "split"
    | "stop"
    | "unplug"
    | "plug"
    | "flask"
    | "terminal"
    | "take-control"
    | "steer"
    | "plus"
    | "rename"
    | "refresh"
    | "reset"
    | "repository"
    | "branch"
    | "pull-request"
    | "issue"
    | "commit"
    | "external"
    | "arrow-right"
    | "arrow-up"
    | "trash"
    | "server"
    | "database"
    | "compact"
    | "warning"
    | "menu"
    | "minus"
    | "stash"
    | "rebase"
    | "dot"
    | "pin"
    | "pin-off"
    | "grip"
    | "folder-plus"
    | "clock"
    | "play"
    | "message-in";
</script>

<script lang="ts">
  let {
    name,
    size = 20,
    label,
    strokeWidth = 1.75,
  } = $props<{
    name: LumeIconName;
    size?: number;
    label?: string;
    strokeWidth?: number;
  }>();
</script>

<svg
  class="lume-icon"
  xmlns="http://www.w3.org/2000/svg"
  viewBox="0 0 24 24"
  width={size}
  height={size}
  fill="none"
  stroke="currentColor"
  stroke-width={name === "trash" ? Math.max(strokeWidth, 2) : strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  role={label ? "img" : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : "true"}
  focusable="false"
>
  {#if label}<title>{label}</title>{/if}
  {#if name === "compact"}
    <path d="M12 3v6m0 0L9 6m3 3 3-3M12 21v-6m0 0-3 3m3-3 3 3M4 12h16" />
  {:else if name === "server"}
    <rect x="4" y="4" width="16" height="6" rx="2" />
    <rect x="4" y="14" width="16" height="6" rx="2" />
    <path d="M8 7h4m-4 10h4M7 10v4m10-4v4" />
    <circle cx="16" cy="7" r="1" fill="currentColor" stroke="none" />
    <circle cx="16" cy="17" r="1" fill="currentColor" stroke="none" />
  {:else if name === "database"}
    <ellipse cx="12" cy="5" rx="8" ry="3" />
    <path d="M4 5v14c0 1.66 3.58 3 8 3s8-1.34 8-3V5M4 12c0 1.66 3.58 3 8 3s8-1.34 8-3" />
  {:else if name === "repository"}
    <path d="M4 18.5V5a2 2 0 0 1 2-2h13v18H6a2 2 0 0 1 0-4h13M8 3v8l2.5-1.5L13 11V3" />
  {:else if name === "branch"}
    <circle cx="6" cy="5" r="2" /><circle cx="6" cy="19" r="2" /><circle cx="18" cy="6" r="2" />
    <path d="M6 7v10M18 8a9 9 0 0 1-9 9H6" />
  {:else if name === "pull-request"}
    <circle cx="6" cy="5" r="2" /><circle cx="6" cy="19" r="2" /><circle cx="18" cy="19" r="2" />
    <path d="M6 7v10M18 17V9a4 4 0 0 0-4-4h-2m3-3-3 3 3 3" />
  {:else if name === "issue"}
    <circle cx="12" cy="12" r="9" /><circle cx="12" cy="12" r="1" fill="currentColor" stroke="none" />
  {:else if name === "commit"}
    <circle cx="12" cy="12" r="4" /><path d="M3 12h5m8 0h5" />
  {:else if name === "external"}
    <path d="M14 3h7v7m0-7L11 13M10 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-5" />
  {:else if name === "arrow-right"}
    <path d="M4 12h16m-6-6 6 6-6 6" />
  {:else if name === "arrow-up"}
    <path d="M12 20V4M6 10l6-6 6 6" />
  {:else if name === "menu"}
    <path d="M4 7h16M4 12h16M4 17h16" />
  {:else if name === "minus"}
    <path d="M5 12h14" />
  {:else if name === "stash"}
    <path d="M4 8h16v10.5a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5Z" />
    <path d="M3 4.5h18V8H3ZM10 12h4" />
  {:else if name === "rebase"}
    <circle cx="6" cy="5" r="2" /><circle cx="6" cy="19" r="2" /><circle cx="18" cy="9" r="2" />
    <path d="M6 7v10M18 11v1a4 4 0 0 1-4 4H8.5" />
  {:else if name === "folder-plus"}
    <path d="M3.5 7.5A2 2 0 0 1 5.5 5.5h4l2 2h1.5" />
    <path d="M3.5 7.5v10a2 2 0 0 0 2 2h13a2 2 0 0 0 2-2V12" />
    <path d="M17.8 2v8.4M13.6 6.2h8.4" />
  {:else if name === "dot"}
    <circle cx="12" cy="12" r="4" fill="currentColor" stroke="none" />
  {:else if name === "warning"}
    <path d="M10.3 4.1 2.9 17a2 2 0 0 0 1.8 3h14.6a2 2 0 0 0 1.8-3L13.7 4.1a2 2 0 0 0-3.4 0Z" />
    <path d="M12 9v4.5M12 17h.01" />
  {:else if name === "inspector"}
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <path d="M14.5 4v16M17.5 8h.01M17.5 12h.01M17.5 16h.01" />
  {:else if name === "layout"}
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <path d="M9 4v16M9 11h12" />
  {:else if name === "settings"}
    <path d="M4 7h5M15 7h5M4 17h9M19 17h1" />
    <rect x="9" y="4.5" width="6" height="5" rx="2" />
    <rect x="13" y="14.5" width="6" height="5" rx="2" />
  {:else if name === "orb"}
    <circle cx="12" cy="12" r="5" />
    <path d="M12 3v2M12 19v2M3 12h2M19 12h2" />
  {:else if name === "search"}
    <circle cx="10.5" cy="10.5" r="5.5" />
    <path d="m14.5 14.5 5 5" />
  {:else if name === "split"}
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <path d="M12 4v16" />
  {:else if name === "close"}
    <path d="m7 7 10 10M17 7 7 17" />
  {:else if name === "maximize"}
    <path d="M10 4H4v6M14 20h6v-6M4.5 9.5 10 4M14 20l5.5-5.5" />
  {:else if name === "restore"}
    <path d="M10 4v6H4M14 20v-6h6M10 10 4.5 4.5M14 14l5.5 5.5" />
  {:else if name === "save"}
    <path d="M5 3.5h11l3 3v14H5zM8 3.5v6h8v-6M8 20.5v-7h8v7" />
  {:else if name === "arrow-down"}
    <path d="M12 4v14M6.5 12.5 12 18l5.5-5.5" />
  {:else if name === "message-in"}
    <path d="M20.5 11.6a7.9 7.9 0 0 1-11.7 6.9L4 20l1.5-4.6a7.9 7.9 0 1 1 15-3.8z" /><path d="M12.6 8.2v6.2M9.9 11.8l2.7 2.6 2.7-2.6" />
  {:else if name === "download"}
    <path d="M12 3.5v10M8 10l4 4 4-4M4 16.5V20h16v-3.5" />
  {:else if name === "diff"}
    <path d="M7 4v16M17 4v16M4 8h6M14 16h6" />
  {:else if name === "columns"}
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <path d="M12 4v16M7 8h2M7 12h2M15 8h2M15 12h2" />
  {:else if name === "copy"}
    <rect x="8" y="8" width="11" height="12" rx="2" />
    <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h2" />
  {:else if name === "sources"}
    <path d="M5 5.5A2.5 2.5 0 0 1 7.5 3H19v15H7.5A2.5 2.5 0 0 0 5 20.5z" />
    <path d="M5 5.5v15M9 7h6M9 11h7" />
  {:else if name === "fork"}
    <circle cx="7" cy="5" r="2" />
    <circle cx="17" cy="6" r="2" />
    <circle cx="17" cy="18" r="2" />
    <path d="M7 7v4a3 3 0 0 0 3 3h5M9 9h4a4 4 0 0 0 4-4" />
  {:else if name === "file"}
    <path d="M6 3h8l4 4v14H6zM14 3v5h4M9 13h6M9 17h4" />
  {:else if name === "shield"}
    <path d="M12 3.5 5 6v5.5c0 4.2 2.8 7.2 7 9 4.2-1.8 7-4.8 7-9V6z" /><path d="m9 12 2 2 4-4" />
  {:else if name === "folder"}
    <path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2.5h7.5A2.5 2.5 0 0 1 21 10v7.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5z" />
  {:else if name === "image"}
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <circle cx="9" cy="9" r="1.6" />
    <path d="m5.5 17 4.2-4.2 3.1 3.1 2.2-2.2 3.5 3.3" />
  {:else if name === "bookmark"}
    <path d="M7 4h10a1 1 0 0 1 1 1v15l-6-3.8L6 20V5a1 1 0 0 1 1-1Z" />
  {:else if name === "note"}
    <path d="M5 4h14v13H9l-4 3v-3H5zM8 8h8M8 12h6" />
  {:else if name === "attachment"}
    <path d="m8 12.5 6.5-6.5a3 3 0 0 1 4.2 4.2l-8.4 8.4a4.5 4.5 0 0 1-6.3-6.3l8-8" />
  {:else if name === "bolt" || name === "bolt-filled"}
    <path d="M13.8 2.5 5.5 13h6.1l-1.4 8.5L18.5 11h-6.1z" fill={name === "bolt-filled" ? "currentColor" : "none"} />
  {:else if name === "mode-default"}
    <path d="M5 7h14M5 12h10M5 17h7" />
  {:else if name === "mode-plan"}
    <path d="M5 4.5h14v15H5zM8 8h8M8 12h6M8 16h3" />
  {:else if name === "goal"}
    <circle cx="12" cy="12" r="8" />
    <circle cx="12" cy="12" r="3.5" />
    <path d="M12 2.5v3M21.5 12h-3M12 21.5v-3M2.5 12h3" />
  {:else if name === "task-list"}
    <path d="m4.5 6.5 1.7 1.7 3-3M11 7h8M4.5 12l1.7 1.7 3-3M11 12h8M5 17h3M11 17h8" />
  {:else if name === "send"}
    <path d="m3.5 11 17-7-6.5 17-3.2-7-7.3-3Z" />
    <path d="m10.8 14 4.5-5" />
  {:else if name === "terminal"}
    <rect x="3" y="4.5" width="18" height="15" rx="3" />
    <path d="m7 9.5 3 2.5-3 2.5M12.5 15H17" />
  {:else if name === "plug"}
    <path d="M9 3v4M15 3v4" />
    <path d="M6.5 7h11v3.5a5.5 5.5 0 0 1-11 0V7Z" />
    <path d="M12 16v1.5a3 3 0 0 0 3 3h2.5" />
  {:else if name === "flask"}
    <path d="M9.5 3.5h5M10.5 3.5v5.8L5.2 18a2 2 0 0 0 1.7 3h10.2a2 2 0 0 0 1.7-3l-5.3-8.7V3.5" />
    <path d="M7.7 15h8.6" />
  {:else if name === "unplug"}
    <path d="m19 5-3 3M9 15l-4 4M7.5 12.5 11.5 16.5M10.5 9.5l4 4" />
    <path d="M7.5 12.5 6 14a3.5 3.5 0 0 0 5 5l1.5-1.5M16.5 11.5 18 10a3.5 3.5 0 0 0-5-5l-1.5 1.5" />
  {:else if name === "stop"}
    <rect x="6.5" y="6.5" width="11" height="11" rx="2.5" fill="currentColor" stroke="none" />
  {:else if name === "take-control"}
    <rect x="8" y="3.5" width="12.5" height="17" rx="3" />
    <path d="M3.5 12h10M10 8.5l3.5 3.5-3.5 3.5" />
  {:else if name === "steer"}
    <path d="M5 17.5c2.8-5.7 6.1-8.3 13.5-9M14.5 5.5l4 3-3 4" />
    <path d="M5 7v3.5" />
  {:else if name === "plus"}
    <path d="M12 5v14M5 12h14" />
  {:else if name === "rename"}
    <path d="m4 20 1.3-5.2L15.6 4.5a2.1 2.1 0 0 1 3 0l.9.9a2.1 2.1 0 0 1 0 3L9.2 18.7Z" />
    <path d="m14 6.1 3.9 3.9M5.3 14.8l3.9 3.9" />
  {:else if name === "reset"}
    <path d="M4.5 12a7.5 7.5 0 1 1 2.2 5.3M4.5 6.5V12H10" />
  {:else if name === "refresh"}
    <path d="M19 8a7.5 7.5 0 1 0 .4 7M19 4v4h-4" />
  {:else if name === "trash"}
    <path d="M3 7h18M9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2M6 7l1.1 13.5a1.5 1.5 0 0 0 1.5 1.4h6.8a1.5 1.5 0 0 0 1.5-1.4L18 7M10 11v7M14 11v7" />
  {:else if name === "chevron-down"}
    <path d="m6.5 9 5.5 5.5L17.5 9" />
  {:else if name === "check"}
    <path d="m5 12.5 4.2 4.2L19 7" />
  {:else if name === "pin"}
    <path d="M12 17v5M9 10.8V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v5.8a2 2 0 0 0 .6 1.4l1.1 1.1A1 1 0 0 1 16 15H8a1 1 0 0 1-.7-1.7l1.1-1.1a2 2 0 0 0 .6-1.4Z" />
  {:else if name === "pin-off"}
    <path d="M12 17v5M3 3l18 18M9 9v1.8a2 2 0 0 1-.6 1.4l-1.1 1.1A1 1 0 0 0 8 15h6.5M15 9.3V5a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v.5" />
  {:else if name === "grip"}
    <circle cx="9" cy="6.5" r="1.2" fill="currentColor" stroke="none" />
    <circle cx="15" cy="6.5" r="1.2" fill="currentColor" stroke="none" />
    <circle cx="9" cy="12" r="1.2" fill="currentColor" stroke="none" />
    <circle cx="15" cy="12" r="1.2" fill="currentColor" stroke="none" />
    <circle cx="9" cy="17.5" r="1.2" fill="currentColor" stroke="none" />
    <circle cx="15" cy="17.5" r="1.2" fill="currentColor" stroke="none" />
  {:else if name === "clock"}
    <circle cx="12" cy="12" r="8.5" />
    <path d="M12 7.5V12l3.2 2" />
  {:else if name === "play"}
    <path d="M7.5 5.8 18.5 12 7.5 18.2Z" fill="currentColor" stroke="none" />
  {/if}
</svg>

<style>
  .lume-icon { display: block; flex: 0 0 auto; overflow: visible; }
</style>
