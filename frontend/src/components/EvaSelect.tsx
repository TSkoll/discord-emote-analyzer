import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectList,
  SelectTrigger,
  SelectValue,
} from "@ui-sdk/react/select";

export interface SelectOption {
  value: string;
  label: string;
}

/** Small wrapper around the EVA-UI Select primitive with the registry's classes. */
export function EvaSelect({
  value,
  onChange,
  options,
  ariaLabel,
  className,
  disabled,
}: {
  value: string;
  onChange: (value: string) => void;
  options: SelectOption[];
  ariaLabel: string;
  className?: string;
  disabled?: boolean;
}) {
  return (
    <div className={["dea-select", className].filter(Boolean).join(" ")}>
      <Select
        value={value}
        onValueChange={(next) => {
          if (typeof next === "string") onChange(next);
        }}
        items={options}
        disabled={disabled}
      >
        <SelectTrigger className="eu-select-trigger dea-select-trigger" aria-label={ariaLabel}>
          <SelectValue />
          <span className="dea-select-caret" aria-hidden="true">
            ▾
          </span>
        </SelectTrigger>
        <SelectContent className="eu-select-content">
          <SelectList className="eu-select-list">
            {options.map((option) => (
              <SelectItem key={option.value} value={option.value} className="eu-select-item">
                <SelectItemText>{option.label}</SelectItemText>
              </SelectItem>
            ))}
          </SelectList>
        </SelectContent>
      </Select>
    </div>
  );
}
