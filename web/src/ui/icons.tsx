/** Line icons, 20 units square. */
const paths = {
  open: "M3 6h5l2 2h7v8H3zM10 14v-4M8 12l2-2 2 2",
  copy: "M7 7h9v9H7zM4 13V4h9",
  link: "M8 12l4-4M9 6l2-2a3 3 0 015 5l-2 2M11 14l-2 2a3 3 0 01-5-5l2-2",
  check: "M4 10.5l4 4 8-9",
  cross: "M5 5l10 10M15 5L5 15",
  person: "M10 10a3 3 0 100-6 3 3 0 000 6zM4 17c.6-3 3-4.5 6-4.5s5.400 1.500 6 4.500",
  money: "M10 3v14M13.500 6.500C13 5.300 11.700 5 10 5 8 5 6.500 5.800 6.500 7.500c0 3.800 7 1.500 7 5.200C13.500 14.300 12 15 10 15c-1.900 0-3.200-.5-3.600-1.800",
  save: "M10 3v9M6.500 8.500L10 12l3.500-3.500M4 16h12",
  pen: "M4 16l1-4 8.500-8.500 3 3L8 15z",
  back: "M8 5L4 9l4 4M4 9h7a4.500 4.500 0 010 9H9",
  key: "M7.500 12.500a3.500 3.500 0 110-7 3.500 3.500 0 010 7zM10.500 9H17v3M14 9v2.500",
} as const;

export function Icon({ name, size = 20 }: { name: keyof typeof paths; size?: number }) {
  return (
    <svg class="icon" width={size} height={size} viewBox="0 0 20 20" aria-hidden="true">
      <path d={paths[name]} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  );
}
