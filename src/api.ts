import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import type {
  AppConfig,
  AppleNotesStatus,
  AppleNotesSyncMode,
  DetectedCloudTarget,
  Note,
  NoteColor,
  NoteListItem,
  StorageChangeResult,
  StorageMode,
  SyncReport,
} from './types';

export const api = {
  listNotes: () => invoke<NoteListItem[]>('list_notes'),
  getNote: (id: string) => invoke<NoteListItem | null>('get_note', { id }),
  createNote: (color?: NoteColor) =>
    invoke<NoteListItem>('create_note', { color: color ?? null }),
  updateNoteContent: (id: string, content: string) =>
    invoke<Note>('update_note_content', { id, content }),
  updateNoteColor: (id: string, color: NoteColor) =>
    invoke<Note>('update_note_color', { id, color }),
  toggleNotePin: (id: string) => invoke<Note>('toggle_note_pin', { id }),
  deleteNote: (id: string) => invoke<void>('delete_note', { id }),

  openNoteWindow: (id: string) => invoke<void>('open_note_window', { id }),
  closeNoteWindow: (id: string) => invoke<void>('close_note_window', { id }),
  showNotesList: () => invoke<void>('show_notes_list'),
  showAllNotes: (includeHidden: boolean) =>
    invoke<void>('show_all_notes', { includeHidden }),
  hideAllNotes: () => invoke<void>('hide_all_notes'),

  getConfig: () => invoke<AppConfig>('get_config'),
  detectCloudTargets: () =>
    invoke<DetectedCloudTarget[]>('detect_cloud_targets_cmd'),
  setStorageDir: (mode: StorageMode, path: string, migrate: boolean) =>
    invoke<StorageChangeResult>('set_storage_dir', { mode, path, migrate }),
  openStorageInFinder: () => invoke<void>('open_storage_in_finder'),

  checkAppleNotesStatus: () =>
    invoke<AppleNotesStatus>('check_apple_notes_status'),
  pushNoteToAppleNotes: (id: string) =>
    invoke<Note>('push_note_to_apple_notes', { id }),
  syncAllAppleNotes: (pull?: boolean) =>
    invoke<SyncReport>('sync_all_apple_notes', { pull: pull ?? null }),
  updateAppleNotesConfig: (
    mode: AppleNotesSyncMode,
    folder: string,
    deleteOnRemove: boolean,
  ) =>
    invoke<AppConfig>('update_apple_notes_config', {
      mode,
      folder,
      deleteOnRemove,
    }),
  openAutomationSettings: () => invoke<void>('open_automation_settings'),

  pickFolder: async (defaultPath?: string): Promise<string | null> => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath,
      title: 'Chọn thư mục lưu và đồng bộ DeskNote',
    });
    return typeof selected === 'string' ? selected : null;
  },

  onListChanged: (cb: () => void): Promise<UnlistenFn> =>
    listen('notes:list-changed', () => cb()),
  onNoteUpdated: (cb: (note: Note) => void): Promise<UnlistenFn> =>
    listen<Note>('note:updated', (e) => cb(e.payload)),
  onExternalUpdated: (cb: (note: Note) => void): Promise<UnlistenFn> =>
    listen<Note>('note:external-updated', (e) => cb(e.payload)),
  onExternalDeleted: (cb: (id: string) => void): Promise<UnlistenFn> =>
    listen<string>('note:external-deleted', (e) => cb(e.payload)),
};
