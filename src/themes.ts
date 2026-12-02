import type { NoteColor } from './types';

export interface NoteTheme {
  id: NoteColor;
  label: string;
  swatch: string;
  headerBg: string;
  bodyBg: string;
  text: string;
  muted: string;
  hover: string;
  border: string;
  isDark: boolean;
}

export const NOTE_COLORS: NoteColor[] = [
  'yellow',
  'green',
  'pink',
  'purple',
  'blue',
  'gray',
  'charcoal',
];

export const NOTE_THEMES: Record<NoteColor, NoteTheme> = {
  yellow: {
    id: 'yellow',
    label: 'Vàng',
    swatch: '#FFE66E',
    headerBg: '#FFF2AB',
    bodyBg: '#FFF7D1',
    text: '#2B2B2B',
    muted: '#6E6642',
    hover: 'rgba(0, 0, 0, 0.08)',
    border: 'rgba(130, 110, 30, 0.16)',
    isDark: false,
  },
  green: {
    id: 'green',
    label: 'Xanh lá',
    swatch: '#A1EF9B',
    headerBg: '#CBF1C4',
    bodyBg: '#E4F9E0',
    text: '#223022',
    muted: '#4C6B4C',
    hover: 'rgba(0, 0, 0, 0.08)',
    border: 'rgba(40, 110, 45, 0.16)',
    isDark: false,
  },
  pink: {
    id: 'pink',
    label: 'Hồng',
    swatch: '#FFAFDF',
    headerBg: '#FFCCE5',
    bodyBg: '#FFE4F1',
    text: '#331F2B',
    muted: '#7A4D66',
    hover: 'rgba(0, 0, 0, 0.08)',
    border: 'rgba(150, 50, 100, 0.16)',
    isDark: false,
  },
  purple: {
    id: 'purple',
    label: 'Tím',
    swatch: '#D7AFFF',
    headerBg: '#E7CFFF',
    bodyBg: '#F2E6FF',
    text: '#2A1F38',
    muted: '#644E80',
    hover: 'rgba(0, 0, 0, 0.08)',
    border: 'rgba(100, 50, 150, 0.16)',
    isDark: false,
  },
  blue: {
    id: 'blue',
    label: 'Xanh dương',
    swatch: '#9EDFFF',
    headerBg: '#CDE9FF',
    bodyBg: '#E2F1FF',
    text: '#1D2C3A',
    muted: '#486680',
    hover: 'rgba(0, 0, 0, 0.08)',
    border: 'rgba(30, 100, 155, 0.16)',
    isDark: false,
  },
  gray: {
    id: 'gray',
    label: 'Xám sáng',
    swatch: '#D2D0CE',
    headerBg: '#E1DFDD',
    bodyBg: '#F3F2F1',
    text: '#262626',
    muted: '#605E5C',
    hover: 'rgba(0, 0, 0, 0.08)',
    border: 'rgba(0, 0, 0, 0.12)',
    isDark: false,
  },
  charcoal: {
    id: 'charcoal',
    label: 'Than chì',
    swatch: '#595959',
    headerBg: '#494745',
    bodyBg: '#333333',
    text: '#F3F2F1',
    muted: '#BDBBB8',
    hover: 'rgba(255, 255, 255, 0.12)',
    border: 'rgba(255, 255, 255, 0.12)',
    isDark: true,
  },
};

export function formatRelativeTime(isoString: string): string {
  const date = new Date(isoString);
  if (Number.isNaN(date.getTime())) return '';

  const now = new Date();
  const diffMs = now.getTime() - date.getTime();
  const diffSec = Math.floor(diffMs / 1000);

  if (diffSec < 45) return 'Vừa xong';
  if (diffSec < 3600) {
    return `${Math.floor(diffSec / 60)} phút trước`;
  }

  const sameDay =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();

  if (sameDay) {
    return date.toLocaleTimeString('vi-VN', {
      hour: '2-digit',
      minute: '2-digit',
    });
  }

  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const isYesterday =
    date.getFullYear() === yesterday.getFullYear() &&
    date.getMonth() === yesterday.getMonth() &&
    date.getDate() === yesterday.getDate();

  if (isYesterday) {
    return 'Hôm qua';
  }

  return date.toLocaleDateString('vi-VN', {
    day: '2-digit',
    month: '2-digit',
  });
}
