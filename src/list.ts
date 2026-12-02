import { api } from './api';
import { formatRelativeTime, NOTE_COLORS, NOTE_THEMES } from './themes';
import type {
  AppConfig,
  AppleNotesSyncMode,
  DetectedCloudTarget,
  NoteColor,
  NoteListItem,
} from './types';

type StatusFilter = 'all' | 'open' | 'pinned';

let allNotes: NoteListItem[] = [];
let currentConfig: AppConfig | null = null;
let cloudTargets: DetectedCloudTarget[] = [];
let statusFilter: StatusFilter = 'all';
let colorFilter: NoteColor | null = null;
let searchQuery = '';
let activePopoverNoteId: string | null = null;
let pendingDeleteId: string | null = null;
let toastTimer: number | null = null;

// DOM refs
const viewList = document.getElementById('view-list') as HTMLElement;
const viewSettings = document.getElementById('view-settings') as HTMLElement;
const notesContainer = document.getElementById('notes-container') as HTMLElement;
const hubStats = document.getElementById('hub-stats') as HTMLElement;
const storagePillLabel = document.getElementById('storage-pill-label') as HTMLElement;
const searchInput = document.getElementById('search-input') as HTMLInputElement;
const btnClearSearch = document.getElementById('btn-clear-search') as HTMLButtonElement;
const colorFilterDots = document.getElementById('color-filter-dots') as HTMLElement;
const btnNewNote = document.getElementById('btn-new-note') as HTMLButtonElement;
const btnSyncNow = document.getElementById('btn-sync-now') as HTMLButtonElement;
const btnOpenSettings = document.getElementById('btn-open-settings') as HTMLButtonElement;
const btnStoragePill = document.getElementById('btn-storage-pill') as HTMLButtonElement;
const btnBackList = document.getElementById('btn-back-list') as HTMLButtonElement;
const btnShowAll = document.getElementById('btn-show-all') as HTMLButtonElement;
const btnHideAll = document.getElementById('btn-hide-all') as HTMLButtonElement;
const hubToast = document.getElementById('hub-toast') as HTMLElement;

// Popover refs
const cardPopover = document.getElementById('card-action-popover') as HTMLElement;
const cardPopoverSwatches = document.getElementById('card-popover-swatches') as HTMLElement;
const actToggleOpen = document.getElementById('card-act-toggle-open') as HTMLButtonElement;
const actPin = document.getElementById('card-act-pin') as HTMLButtonElement;
const actApple = document.getElementById('card-act-apple') as HTMLButtonElement;
const actDelete = document.getElementById('card-act-delete') as HTMLButtonElement;

// Settings refs
const cloudTargetsList = document.getElementById('cloud-targets-list') as HTMLElement;
const chkMigrateNotes = document.getElementById('chk-migrate-notes') as HTMLInputElement;
const btnPickCustomFolder = document.getElementById('btn-pick-custom-folder') as HTMLButtonElement;
const btnOpenFinder = document.getElementById('btn-open-finder') as HTMLButtonElement;
const currentStoragePath = document.getElementById('current-storage-path') as HTMLElement;
const inputAppleFolder = document.getElementById('input-apple-folder') as HTMLInputElement;
const selectAppleMode = document.getElementById('select-apple-mode') as HTMLSelectElement;
const chkAppleDelete = document.getElementById('chk-apple-delete') as HTMLInputElement;
const btnSaveAppleConfig = document.getElementById('btn-save-apple-config') as HTMLButtonElement;
const btnTestApple = document.getElementById('btn-test-apple') as HTMLButtonElement;
const btnSyncAppleAll = document.getElementById('btn-sync-apple-all') as HTMLButtonElement;
const appleStatusBanner = document.getElementById('apple-status-banner') as HTMLElement;
const appleStatusText = document.getElementById('apple-status-text') as HTMLElement;
const btnOpenAutomation = document.getElementById('btn-open-automation') as HTMLButtonElement;

function showToast(message: string, durationMs = 2600): void {
  hubToast.textContent = message;
  hubToast.hidden = false;
  if (toastTimer !== null) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    hubToast.hidden = true;
    toastTimer = null;
  }, durationMs);
}

function storageModeShortLabel(cfg: AppConfig): string {
  switch (cfg.storage_mode) {
    case 'i-cloud-drive':
      return 'iCloud Drive';
    case 'google-drive':
      return 'Google Drive';
    case 'custom':
      return 'Thư mục đồng bộ';
    default:
      return 'Local';
  }
}

function installFocusgroupFallback(): void {
  if ('focusGroup' in HTMLElement.prototype) return;
  document.querySelectorAll<HTMLElement>('[focusgroup~="menu"]').forEach((group) => {
    group.setAttribute('role', 'menu');
    group.querySelectorAll<HTMLButtonElement>('button.menu-item:not([role])').forEach((item) => {
      item.setAttribute('role', 'menuitem');
    });
    group.addEventListener(
      'keydown',
      (event) => {
        if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
        const items = [...group.querySelectorAll<HTMLButtonElement>('button.menu-item')].filter(
          (item) => !item.disabled,
        );
        if (items.length === 0) return;
        const current = items.indexOf(document.activeElement as HTMLButtonElement);
        const next =
          event.key === 'Home'
            ? 0
            : event.key === 'End'
              ? items.length - 1
              : (current + (event.key === 'ArrowUp' ? -1 : 1) + items.length) % items.length;
        event.preventDefault();
        items[next].focus({ preventScroll: true });
      },
      true,
    );
  });
}

function renderColorFilterDots(): void {
  colorFilterDots.innerHTML = '';
  for (const color of NOTE_COLORS) {
    const theme = NOTE_THEMES[color];
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `color-dot-btn${colorFilter === color ? ' active' : ''}`;
    btn.style.backgroundColor = theme.swatch;
    btn.title = `Lọc màu ${theme.label}`;
    btn.setAttribute('aria-label', `Lọc màu ${theme.label}`);
    btn.setAttribute('aria-pressed', String(colorFilter === color));
    btn.addEventListener('click', () => {
      colorFilter = colorFilter === color ? null : color;
      renderColorFilterDots();
      renderNotes();
    });
    colorFilterDots.appendChild(btn);
  }
}

function getFilteredNotes(): NoteListItem[] {
  const q = searchQuery.trim().toLowerCase();
  return allNotes.filter((item) => {
    if (statusFilter === 'open' && !item.is_open) return false;
    if (statusFilter === 'pinned' && !item.pinned) return false;
    if (colorFilter && item.color !== colorFilter) return false;
    if (!q) return true;
    const colorLabel = NOTE_THEMES[item.color].label.toLowerCase();
    return item.content.toLowerCase().includes(q) || colorLabel.includes(q);
  });
}

function renderNotes(): void {
  const total = allNotes.length;
  const openCount = allNotes.filter((n) => n.is_open).length;
  hubStats.textContent =
    total === 0
      ? 'Chưa có ghi chú nào'
      : `${total} ghi chú • ${openCount} đang mở trên desktop`;

  const filtered = getFilteredNotes();
  notesContainer.innerHTML = '';

  if (filtered.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'empty-state';
    const msg = document.createElement('p');
    msg.textContent =
      total === 0
        ? 'Nhấn nút + để tạo ghi chú đầu tiên trên màn hình.'
        : 'Không tìm thấy ghi chú phù hợp với bộ lọc hiện tại.';
    empty.appendChild(msg);

    if (total === 0) {
      const createBtn = document.createElement('button');
      createBtn.type = 'button';
      createBtn.className = 'primary-btn';
      createBtn.textContent = '+ Tạo ghi chú mới';
      createBtn.addEventListener('click', () => void handleCreateNote());
      empty.appendChild(createBtn);
    }
    notesContainer.appendChild(empty);
    return;
  }

  for (const note of filtered) {
    const theme = NOTE_THEMES[note.color];
    const card = document.createElement('article');
    card.className = 'note-card';
    card.setAttribute('role', 'listitem');
    card.dataset.noteId = note.id;

    const ribbon = document.createElement('div');
    ribbon.className = 'note-card-ribbon';
    ribbon.style.backgroundColor = theme.swatch;

    const inner = document.createElement('div');
    inner.className = 'note-card-inner';

    const top = document.createElement('div');
    top.className = 'note-card-top';

    const meta = document.createElement('div');
    meta.className = 'note-card-meta';

    const badge = document.createElement('span');
    badge.className = `state-badge${note.is_open ? ' is-open' : ''}`;
    badge.innerHTML = `<span class="state-badge-dot"></span>${note.is_open ? 'Đang mở' : 'Đang ẩn'}`;
    meta.appendChild(badge);

    if (note.pinned) {
      const pinTag = document.createElement('span');
      pinTag.className = 'mini-tag';
      pinTag.textContent = '📌 Ghim';
      meta.appendChild(pinTag);
    }

    if (note.apple_note_id) {
      const appleTag = document.createElement('span');
      appleTag.className = 'mini-tag';
      appleTag.title = 'Đã liên kết với Apple Notes';
      appleTag.textContent = ' Notes';
      meta.appendChild(appleTag);
    }

    const controls = document.createElement('div');
    controls.className = 'note-card-controls';

    const time = document.createElement('span');
    time.className = 'note-time';
    time.textContent = formatRelativeTime(note.updated_at);
    controls.appendChild(time);

    const toggleWinBtn = document.createElement('button');
    toggleWinBtn.type = 'button';
    toggleWinBtn.className = 'card-btn';
    toggleWinBtn.textContent = note.is_open ? 'Ẩn' : 'Mở';
    toggleWinBtn.title = note.is_open
      ? 'Đóng tạm cửa sổ note con (vẫn giữ trong Hub)'
      : 'Mở cửa sổ note con trên desktop';
    toggleWinBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      if (note.is_open) {
        void api.closeNoteWindow(note.id);
      } else {
        void api.openNoteWindow(note.id);
      }
    });
    controls.appendChild(toggleWinBtn);

    const moreBtn = document.createElement('button');
    moreBtn.type = 'button';
    moreBtn.className = 'card-btn more-btn';
    moreBtn.textContent = '⋯';
    moreBtn.title = 'Thao tác khác';
    moreBtn.setAttribute('aria-label', 'Thao tác ghi chú');
    moreBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      openCardPopover(note, moreBtn);
    });
    controls.appendChild(moreBtn);

    top.append(meta, controls);

    const preview = document.createElement('div');
    const trimmed = note.content.trim();
    preview.className = `note-preview${trimmed ? '' : ' empty'}`;
    preview.textContent = trimmed || 'Ghi chú trống — nhấp đúp để viết...';

    inner.append(top, preview);
    card.append(ribbon, inner);

    card.addEventListener('dblclick', () => {
      void api.openNoteWindow(note.id);
    });

    card.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      openCardPopover(note, moreBtn);
    });

    notesContainer.appendChild(card);
  }
}

function positionPopoverNearTrigger(popover: HTMLElement, anchor: HTMLElement): void {
  const rect = anchor.getBoundingClientRect();
  const popRect = popover.getBoundingClientRect();
  const pad = 8;
  const maxLeft = Math.max(pad, window.innerWidth - popRect.width - pad);
  const left = Math.min(Math.max(pad, rect.right - popRect.width), maxLeft);
  let top = rect.bottom + 4;
  if (top + popRect.height > window.innerHeight - pad) {
    top = Math.max(pad, rect.top - popRect.height - 4);
  }
  popover.style.left = `${left}px`;
  popover.style.top = `${top}px`;
}

function openCardPopover(note: NoteListItem, trigger: HTMLElement): void {
  activePopoverNoteId = note.id;
  pendingDeleteId = null;

  cardPopoverSwatches.innerHTML = '';
  for (const color of NOTE_COLORS) {
    const theme = NOTE_THEMES[color];
    const sw = document.createElement('button');
    sw.type = 'button';
    sw.className = 'popover-swatch';
    sw.style.backgroundColor = theme.swatch;
    sw.style.color = theme.isDark ? '#fff' : '#222';
    sw.title = theme.label;
    sw.textContent = note.color === color ? '✓' : '';
    sw.addEventListener('click', async () => {
      cardPopover.hidePopover();
      await api.updateNoteColor(note.id, color);
    });
    cardPopoverSwatches.appendChild(sw);
  }

  actToggleOpen.textContent = note.is_open ? 'Ẩn cửa sổ khỏi desktop' : 'Mở cửa sổ note con';
  actPin.setAttribute('aria-checked', String(note.pinned));
  actApple.textContent = note.apple_note_id
    ? 'Cập nhật lên Apple Notes'
    : 'Tạo note trong Apple Notes';
  actDelete.textContent = 'Xoá ghi chú';

  if (cardPopover.matches(':popover-open')) {
    cardPopover.hidePopover();
  }
  cardPopover.showPopover();
  positionPopoverNearTrigger(cardPopover, trigger);
}

async function refreshNotes(): Promise<void> {
  try {
    allNotes = await api.listNotes();
    renderNotes();
  } catch (err) {
    showToast(`Lỗi tải ghi chú: ${String(err)}`);
  }
}

async function refreshConfigAndTargets(): Promise<void> {
  try {
    const [cfg, targets] = await Promise.all([
      api.getConfig(),
      api.detectCloudTargets(),
    ]);
    currentConfig = cfg;
    cloudTargets = targets;
    storagePillLabel.textContent = storageModeShortLabel(cfg);
    renderSettings();
  } catch (err) {
    showToast(`Lỗi tải cấu hình: ${String(err)}`);
  }
}

function renderSettings(): void {
  if (!currentConfig) return;
  currentStoragePath.textContent = currentConfig.storage_dir;
  inputAppleFolder.value = currentConfig.apple_notes_folder;
  selectAppleMode.value = currentConfig.apple_notes_mode;
  chkAppleDelete.checked = currentConfig.apple_notes_delete_on_remove;

  cloudTargetsList.innerHTML = '';
  for (const target of cloudTargets) {
    const isActive = currentConfig.storage_dir === target.path;
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `cloud-option${isActive ? ' active' : ''}`;
    btn.disabled = !target.available;

    const info = document.createElement('div');
    const lbl = document.createElement('div');
    lbl.className = 'cloud-option-label';
    lbl.textContent = target.label;
    const p = document.createElement('div');
    p.className = 'cloud-option-path';
    p.textContent = target.path;
    info.append(lbl, p);

    const badge = document.createElement('span');
    badge.className = 'cloud-badge';
    badge.textContent = isActive
      ? 'Đang dùng'
      : target.available
        ? 'Chọn'
        : 'Chưa cài';

    btn.append(info, badge);
    btn.addEventListener('click', () => {
      if (isActive) return;
      void switchStorage(target.mode, target.path);
    });
    cloudTargetsList.appendChild(btn);
  }
}

async function switchStorage(
  mode: AppConfig['storage_mode'],
  path: string,
): Promise<void> {
  try {
    const res = await api.setStorageDir(mode, path, chkMigrateNotes.checked);
    currentConfig = res.config;
    storagePillLabel.textContent = storageModeShortLabel(res.config);
    renderSettings();
    await refreshNotes();
    showToast(
      res.copied_count > 0
        ? `Đã chuyển thư mục & sao chép ${res.copied_count} ghi chú (${res.total_notes} tổng cộng)`
        : `Đã chuyển thư mục lưu trữ (${res.total_notes} ghi chú)`,
    );
  } catch (err) {
    showToast(`Không thể đổi thư mục: ${String(err)}`, 4000);
  }
}

function showAppleStatus(ok: boolean, message: string, permDenied = false): void {
  appleStatusBanner.hidden = false;
  appleStatusBanner.className = `status-banner ${ok ? 'ok' : 'warn'}`;
  appleStatusText.textContent = message;
  btnOpenAutomation.hidden = !permDenied;
}

async function handleCreateNote(): Promise<void> {
  try {
    await api.createNote(colorFilter ?? undefined);
  } catch (err) {
    showToast(`Không thể tạo ghi chú: ${String(err)}`);
  }
}

async function handleSyncAppleAll(): Promise<void> {
  btnSyncNow.classList.add('spinning');
  btnSyncNow.disabled = true;
  try {
    const pull = currentConfig?.apple_notes_mode === 'two-way';
    const report = await api.syncAllAppleNotes(pull);
    if (report.errors.length > 0) {
      const firstErr = report.errors[0];
      const permDenied = firstErr.toLowerCase().includes('permission');
      showAppleStatus(false, firstErr, permDenied);
      showToast(`Sync Apple Notes gặp lỗi: ${firstErr}`, 4200);
    } else {
      const msg = `Apple Notes: đẩy ${report.pushed}, kéo ${report.pulled}, nhập mới ${report.created_local}`;
      showAppleStatus(true, msg, false);
      showToast(msg);
    }
    await refreshNotes();
  } catch (err) {
    showToast(`Lỗi đồng bộ Apple Notes: ${String(err)}`, 4000);
  } finally {
    btnSyncNow.classList.remove('spinning');
    btnSyncNow.disabled = false;
  }
}

function toggleSettings(open: boolean): void {
  viewList.hidden = open;
  viewSettings.hidden = !open;
  if (open) {
    void refreshConfigAndTargets();
  }
}

function bindEvents(): void {
  btnNewNote.addEventListener('click', () => void handleCreateNote());
  btnSyncNow.addEventListener('click', () => void handleSyncAppleAll());
  btnOpenSettings.addEventListener('click', () => toggleSettings(viewSettings.hidden));
  btnStoragePill.addEventListener('click', () => toggleSettings(true));
  btnBackList.addEventListener('click', () => toggleSettings(false));

  btnShowAll.addEventListener('click', async () => {
    const anyHidden = allNotes.some((n) => !n.is_open);
    await api.showAllNotes(anyHidden);
  });

  btnHideAll.addEventListener('click', async () => {
    await api.hideAllNotes();
  });

  searchInput.addEventListener('input', () => {
    searchQuery = searchInput.value;
    btnClearSearch.hidden = searchQuery.length === 0;
    renderNotes();
  });

  btnClearSearch.addEventListener('click', () => {
    searchQuery = '';
    searchInput.value = '';
    btnClearSearch.hidden = true;
    renderNotes();
    searchInput.focus();
  });

  document.querySelectorAll<HTMLButtonElement>('.filter-tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      statusFilter = (tab.dataset.filter as StatusFilter) || 'all';
      document.querySelectorAll<HTMLButtonElement>('.filter-tab').forEach((t) => {
        const active = t === tab;
        t.classList.toggle('active', active);
        t.setAttribute('aria-selected', String(active));
      });
      renderNotes();
    });
  });

  // Card popover actions
  actToggleOpen.addEventListener('click', async () => {
    const id = activePopoverNoteId;
    cardPopover.hidePopover();
    if (!id) return;
    const item = allNotes.find((n) => n.id === id);
    if (!item) return;
    if (item.is_open) {
      await api.closeNoteWindow(id);
    } else {
      await api.openNoteWindow(id);
    }
  });

  actPin.addEventListener('click', async () => {
    const id = activePopoverNoteId;
    cardPopover.hidePopover();
    if (!id) return;
    await api.toggleNotePin(id);
  });

  actApple.addEventListener('click', async () => {
    const id = activePopoverNoteId;
    cardPopover.hidePopover();
    if (!id) return;
    showToast('Đang đẩy sang Apple Notes...');
    try {
      await api.pushNoteToAppleNotes(id);
      showToast('Đã đồng bộ ghi chú sang Apple Notes ✓');
      await refreshNotes();
    } catch (err) {
      showToast(`Lỗi Apple Notes: ${String(err)}`, 4200);
    }
  });

  actDelete.addEventListener('click', async () => {
    const id = activePopoverNoteId;
    if (!id) return;
    if (pendingDeleteId !== id) {
      pendingDeleteId = id;
      actDelete.textContent = 'Nhấn lần nữa để xoá vĩnh viễn';
      return;
    }
    pendingDeleteId = null;
    cardPopover.hidePopover();
    await api.deleteNote(id);
    showToast('Đã xoá ghi chú');
  });

  // Settings actions
  btnPickCustomFolder.addEventListener('click', async () => {
    const chosen = await api.pickFolder(currentConfig?.storage_dir);
    if (chosen) {
      await switchStorage('custom', chosen);
    }
  });

  btnOpenFinder.addEventListener('click', async () => {
    try {
      await api.openStorageInFinder();
    } catch (err) {
      showToast(`Không mở được Finder: ${String(err)}`);
    }
  });

  btnSaveAppleConfig.addEventListener('click', async () => {
    try {
      const mode = selectAppleMode.value as AppleNotesSyncMode;
      const folder = inputAppleFolder.value.trim() || 'DeskNote';
      currentConfig = await api.updateAppleNotesConfig(
        mode,
        folder,
        chkAppleDelete.checked,
      );
      showToast('Đã lưu cấu hình Apple Notes');
    } catch (err) {
      showToast(`Lỗi lưu cấu hình: ${String(err)}`);
    }
  });

  btnTestApple.addEventListener('click', async () => {
    try {
      const status = await api.checkAppleNotesStatus();
      showAppleStatus(status.ready, status.message, status.permission_denied);
    } catch (err) {
      showAppleStatus(false, String(err), false);
    }
  });

  btnSyncAppleAll.addEventListener('click', () => void handleSyncAppleAll());
  btnOpenAutomation.addEventListener('click', () => void api.openAutomationSettings());

  // Global keyboard shortcuts inside Hub
  window.addEventListener('keydown', (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      if (!viewSettings.hidden) toggleSettings(false);
      searchInput.focus();
      searchInput.select();
    } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'n') {
      e.preventDefault();
      void handleCreateNote();
    } else if (e.key === 'Escape' && !viewSettings.hidden) {
      toggleSettings(false);
    }
  });
}

async function init(): Promise<void> {
  installFocusgroupFallback();
  renderColorFilterDots();
  bindEvents();
  await Promise.all([refreshNotes(), refreshConfigAndTargets()]);

  await api.onListChanged(() => {
    void refreshNotes();
  });
}

void init();
