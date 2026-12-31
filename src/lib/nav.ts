export type SectionId = 'apps' | 'devices' | 'profiles' | 'diagnostics' | 'settings';

export const NAV_ITEMS: { id: SectionId; label: string }[] = [
  { id: 'apps', label: 'Apps' },
  { id: 'devices', label: 'Devices' },
  { id: 'profiles', label: 'Profiles' },
  { id: 'diagnostics', label: 'Diagnostics' },
  { id: 'settings', label: 'Settings' },
];
