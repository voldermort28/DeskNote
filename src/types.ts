export type NoteColor =
  | 'yellow'
  | 'green'
  | 'pink'
  | 'purple'
  | 'blue'
  | 'gray'
  | 'charcoal';

export interface Note {
  id: string;
  content: string;
  color: NoteColor;
  created_at: string;
  updated_at: string;
  pinned: boolean;
  apple_note_id: string | null;
  apple_note_synced_at: string | null;
}

export interface NoteListItem extends Note {
  is_open: boolean;
}

export type StorageMode = 'local' | 'i-cloud-drive' | 'google-drive' | 'custom';

export type AppleNotesSyncMode = 'manual' | 'auto-push' | 'two-way';

export interface AppConfig {
  storage_mode: StorageMode;
  storage_dir: string;
  apple_notes_mode: AppleNotesSyncMode;
  apple_notes_folder: string;
  apple_notes_delete_on_remove: boolean;
}

export interface DetectedCloudTarget {
  mode: StorageMode;
  label: string;
  path: string;
  available: boolean;
}

export interface AppleNotesStatus {
  ready: boolean;
  permission_denied: boolean;
  folder_exists: boolean;
  message: string;
}

export interface SyncReport {
  pushed: number;
  pulled: number;
  created_local: number;
  errors: string[];
  synced_at: string;
}

export interface StorageChangeResult {
  config: AppConfig;
  copied_count: number;
  total_notes: number;
}
