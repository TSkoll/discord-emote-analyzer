import { SegmentedControl, SegmentedControlItem } from "@ui-sdk/react/segmented-control";
import { EVA_THEMES } from "@/components/evangelion/theme";
import { isEvaTheme, useTheme } from "@/theme/ThemeContext";

export function ThemeSwitch() {
  const { theme, setTheme } = useTheme();

  return (
    <div className="dea-theme-switch">
      <span className="dea-control-label" aria-hidden="true">
        THEME
      </span>
      <SegmentedControl
        value={theme}
        onValueChange={(value) => {
          if (value && isEvaTheme(value)) setTheme(value);
        }}
        className="eu-seg eu-theme-seg"
        aria-label="EVA-UI theme"
      >
        {EVA_THEMES.map((item) => (
          <SegmentedControlItem key={item.id} value={item.id} className="eu-seg-item">
            {item.label.toUpperCase()}
          </SegmentedControlItem>
        ))}
      </SegmentedControl>
    </div>
  );
}
