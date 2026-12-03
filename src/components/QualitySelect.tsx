export const qualityOptions = [
  ['best', 'Best available'], ['4320', '8K'], ['2160', '4K'],
  ['1440', '1440p'], ['1080', '1080p'], ['720', '720p'],
  ['480', '480p'], ['360', '360p'], ['240', '240p'], ['144', '144p'],
  ['audio', 'Audio only'],
] as const;

export function QualitySelect({ value, onChange, disabled = false }: {
  value: string; onChange: (quality: string) => void; disabled?: boolean;
}) {
  return <label className="saved-quality">Quality
    <select value={value} onChange={event => onChange(event.target.value)} disabled={disabled}>
      {qualityOptions.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
    </select>
  </label>;
}
