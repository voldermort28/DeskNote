import { api } from './api';
import { NOTE_COLORS, NOTE_THEMES } from './themes';
import type { Note, NoteColor } from './types';

const params = new URLSearchParams(window.location.search);
const noteId = params.get('id') || '';

let currentNote: Note | null = null;
let saveTimer: number | null = null;
let statusTimer: number | null = null;
let isComposing = false;
let dirty = false;
let confirmDeleteArmed = false;

const shell = document.getElementById('note-shell') as HTMLElement;
const editor = document.getElementById('note-editor') as HTMLTextAreaElement;
const btnNew = document.getElementById('btn-note-new') as HTMLButtonElement;
const btnHub = document.getElementById('btn-note-hub') as HTMLButtonElement;
const btnPin = document.getElementById('btn-note-pin') as HTMLButtonElement;
const btnMenu = document.getElementById('btn-note-menu') as HTMLButtonElement;
const btnClose = document.getElementById('btn-note-close') as HTMLButtonElement;
const menuPopover = document.getElementById('note-menu-popover') as HTMLElement;
const colorStrip = document.getElementById('note-color-strip') as HTMLElement;
const actPin = document.getElementById('act-pin') as HTMLButtonElement;
const actHub = document.getElementById('act-hub') as HTMLButtonElement;
const actApple = document.getElementById('act-apple') as HTMLButtonElement;
const actAppleLabel = document.getElementById('act-apple-label') as HTMLElement;
const actDelete = document.getElementById('act-delete') as HTMLButtonElement;
const noteStatus = document.getElementById('note-status') as HTMLElement;

function showStatus(msg: string, durationMs = 2200): void {
  noteStatus.textContent = msg;
  noteStatus.hidden = false;
  if (statusTimer !== null) window.clearTimeout(statusTimer);
  statusTimer = window.setTimeout(() => {
    noteStatus.hidden = true;
    statusTimer = null;
  }, durationMs);
}

function applyTheme(color: NoteColor): void {
  const theme = NOTE_THEMES[color] ?? NOTE_THEMES.yellow;
  shell.dataset.color = theme.id;
  shell.style.setProperty('--note-header-bg', theme.headerBg);
  shell.style.setProperty('--note-body-bg', theme.bodyBg);
  shell.style.setProperty('--note-text', theme.text);
  shell.style.setProperty('--note-muted', theme.muted);
  shell.style.setProperty('--note-hover', theme.hover);
  shell.style.setProperty('--note-border', theme.border);
  renderColorStrip(theme.id);
}

function applyPinState(pinned: boolean): void {
  btnPin.setAttribute('aria-pressed', String(pinned));
  btnPin.title = pinned ? 'Bỏ ghim nổi trên cùng' : 'Ghim nổi trên cùng';
  actPin.setAttribute('aria-checked', String(pinned));
}

function applyAppleLabel(appleNoteId: string | null): void {
  actAppleLabel.textContent = appleNoteId
    ? 'Cập nhật Apple Notes ✓'
    : 'Đẩy sang Apple Notes';
}

function renderColorStrip(activeColor: NoteColor): void {
  colorStrip.innerHTML = '';
  for (const color of NOTE_COLORS) {
    const theme = NOTE_THEMES[color];
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'note-swatch-btn';
    btn.style.backgroundColor = theme.swatch;
    btn.style.color = theme.isDark ? '#fff' : '#222';
    btn.title = theme.label;
    btn.setAttribute('aria-label', `Màu ${theme.label}`);
    btn.textContent = activeColor === color ? '✓' : '';
    btn.addEventListener('click', async () => {
      menuPopover.hidePopover();
      if (!currentNote || currentNote.color === color) return;
      applyTheme(color);
      currentNote = await api.updateNoteColor(noteId, color);
    });
    colorStrip.appendChild(btn);
  }
}

async function flushSave(): Promise<void> {
  if (!noteId || !dirty) return;
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  const content = editor.value;
  dirty = false;
  try {
    currentNote = await api.updateNoteContent(noteId, content);
  } catch (err) {
    dirty = true;
    showStatus(`Lỗi lưu: ${String(err)}`, 3200);
  }
}

function scheduleSave(): void {
  dirty = true;
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void flushSave();
  }, 260);
}

function installFocusgroupFallback(): void {
  if ('focusGroup' in HTMLElement.prototype) return;
  const group = menuPopover.querySelector<HTMLElement>('[focusgroup~="menu"]');
  if (!group) return;
  group.setAttribute('role', 'menu');
  group.querySelectorAll<HTMLButtonElement>('button.note-menu-item:not([role])').forEach((item) => {
    item.setAttribute('role', 'menuitem');
  });
  group.addEventListener(
    'keydown',
    (event) => {
      if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
      const items = [...group.querySelectorAll<HTMLButtonElement>('button.note-menu-item')];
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
}

function bindEvents(): void {
  // Vietnamese IME-safe editing
  editor.addEventListener('compositionstart', () => {
    isComposing = true;
  });

  editor.addEventListener('compositionend', () => {
    isComposing = false;
    scheduleSave();
  });

  editor.addEventListener('input', () => {
    if (!isComposing) {
      scheduleSave();
    }
  });

  editor.addEventListener('blur', () => {
    void flushSave();
  });

  window.addEventListener('beforeunload', () => {
    void flushSave();
  });

  btnNew.addEventListener('click', () => {
    void api.createNote(currentNote?.color ?? 'yellow');
  });

  btnHub.addEventListener('click', () => {
    void api.showNotesList();
  });

  btnPin.addEventListener('click', async () => {
    if (!noteId) return;
    currentNote = await api.toggleNotePin(noteId);
    applyPinState(currentNote.pinned);
  });

  btnMenu.addEventListener('click', () => {
    confirmDeleteArmed = false;
    actDelete.textContent = 'Xoá ghi chú';
    if (menuPopover.matches(':popover-open')) {
      menuPopover.hidePopover();
    } else {
      menuPopover.showPopover();
    }
  });

  menuPopover.addEventListener('toggle', (e) => {
    const open = (e as ToggleEvent).newState === 'open';
    shell.classList.toggle('menu-open', open);
    btnMenu.setAttribute('aria-expanded', String(open));
    if (!open) {
      confirmDeleteArmed = false;
      actDelete.textContent = 'Xoá ghi chú';
    }
  });

  btnClose.addEventListener('click', async () => {
    await flushSave();
    await api.closeNoteWindow(noteId);
  });

  actPin.addEventListener('click', async () => {
    menuPopover.hidePopover();
    if (!noteId) return;
    currentNote = await api.toggleNotePin(noteId);
    applyPinState(currentNote.pinned);
  });

  actHub.addEventListener('click', () => {
    menuPopover.hidePopover();
    void api.showNotesList();
  });

  actApple.addEventListener('click', async () => {
    menuPopover.hidePopover();
    await flushSave();
    showStatus('Đang đồng bộ Apple Notes...');
    try {
      currentNote = await api.pushNoteToAppleNotes(noteId);
      applyAppleLabel(currentNote.apple_note_id);
      showStatus('Đã đồng bộ Apple Notes ✓');
    } catch (err) {
      showStatus(`Lỗi Apple Notes: ${String(err)}`, 4000);
    }
  });

  actDelete.addEventListener('click', async () => {
    if (!confirmDeleteArmed) {
      confirmDeleteArmed = true;
      actDelete.textContent = 'Bấm lần nữa để xoá vĩnh viễn';
      return;
    }
    menuPopover.hidePopover();
    await api.deleteNote(noteId);
  });

  window.addEventListener('keydown', (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'n') {
      e.preventDefault();
      void api.createNote(currentNote?.color ?? 'yellow');
    } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'l') {
      e.preventDefault();
      void api.showNotesList();
    } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'w') {
      e.preventDefault();
      void flushSave().then(() => api.closeNoteWindow(noteId));
    }
  });
}

async function init(): Promise<void> {
  if (!noteId) {
    editor.placeholder = 'Thiếu mã ghi chú.';
    editor.disabled = true;
    return;
  }

  installFocusgroupFallback();
  bindEvents();

  const loaded = await api.getNote(noteId);
  if (!loaded) {
    await api.closeNoteWindow(noteId);
    return;
  }

  currentNote = loaded;
  editor.value = loaded.content;
  applyTheme(loaded.color);
  applyPinState(loaded.pinned);
  applyAppleLabel(loaded.apple_note_id);

  // Place caret cleanly at end for immediate typing on newly created notes
  if (loaded.content.length === 0) {
    editor.focus();
  }

  await api.onNoteUpdated((updated) => {
    if (updated.id !== noteId) return;
    currentNote = updated;
    applyTheme(updated.color);
    applyPinState(updated.pinned);
    applyAppleLabel(updated.apple_note_id);
  });

  await api.onExternalUpdated((updated) => {
    if (updated.id !== noteId) return;
    currentNote = updated;
    applyTheme(updated.color);
    applyPinState(updated.pinned);
    applyAppleLabel(updated.apple_note_id);
    if (!isComposing && !dirty && editor.value !== updated.content) {
      editor.value = updated.content;
      showStatus('Đã cập nhật từ bản đồng bộ mới nhất');
    }
  });
}

void init();
