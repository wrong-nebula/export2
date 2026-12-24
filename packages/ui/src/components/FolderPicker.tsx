import { useState, type ReactNode } from "react";
import { NenIcon } from "../icons";
import { Button } from "./Button";
import { Badge } from "./Primitives";

export interface FolderPickerProps {
  id: string;
  label: string;
  role?: "input" | "output";
  value: string;
  placeholder?: string;
  badge?: string;
  badgeTone?: "neutral" | "accent" | "ok" | "danger";
  hint?: ReactNode;
  disabled?: boolean;
  onChange: (next: string) => void;
  onPick: () => void | Promise<void>;
  onClear?: () => void;
  onDropFolder?: (files: FileList) => void;
}

/**
 * Studio FolderPicker combining a native OS directory dialog trigger,
 * direct monospace path editing, clear action, and drag-and-drop support.
 */
export function FolderPicker({
  id,
  label,
  role = "input",
  value,
  placeholder = "/path/to/folder",
  badge,
  badgeTone = "neutral",
  hint,
  disabled = false,
  onChange,
  onPick,
  onClear,
  onDropFolder,
}: FolderPickerProps) {
  const [dragging, setDragging] = useState(false);
  const [picking, setPicking] = useState(false);

  const handlePick = async () => {
    if (disabled || picking) return;
    setPicking(true);
    try {
      await onPick();
    } finally {
      setPicking(false);
    }
  };

  return (
    <div
      className={`e2-folder-card ${value ? "has-value" : ""} ${dragging ? "is-dragging" : ""}`}
      onDragOver={(e) => {
        if (!onDropFolder || disabled) return;
        e.preventDefault();
        setDragging(true);
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={(e) => {
        if (!onDropFolder || disabled) return;
        e.preventDefault();
        setDragging(false);
        if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
          onDropFolder(e.dataTransfer.files);
        }
      }}
    >
      <div className="e2-folder-head">
        <label className="e2-folder-label" htmlFor={id}>
          <NenIcon
            name={role === "input" ? "import" : "export"}
            size={14}
            className="e2-folder-role-icon"
          />
          <span>{label}</span>
        </label>
        {badge ? (
          <Badge tone={badgeTone}>{badge}</Badge>
        ) : (
          <Badge>{value ? "Ready" : "Not set"}</Badge>
        )}
      </div>

      <div className="e2-folder-control">
        <div className="e2-folder-input-wrap">
          <NenIcon name="collection" size={14} className="e2-folder-leading-icon" />
          <input
            id={id}
            type="text"
            className="e2-input e2-mono e2-folder-input"
            value={value}
            placeholder={placeholder}
            disabled={disabled}
            onChange={(e) => onChange(e.target.value)}
          />
          {value && !disabled && (
            <button
              type="button"
              className="e2-folder-clear"
              aria-label={`Clear ${label}`}
              title={`Clear ${label}`}
              onClick={() => {
                if (onClear) onClear();
                else onChange("");
              }}
            >
              <NenIcon name="clear" size={12} />
            </button>
          )}
        </div>

        <Button
          size="md"
          disabled={disabled || picking}
          onClick={() => void handlePick()}
          aria-label={`Choose ${label}`}
        >
          <NenIcon name="collection" size={14} animate="hover" />
          {picking ? "Choosing…" : "Choose…"}
        </Button>
      </div>

      {hint && <div className="e2-folder-hint">{hint}</div>}
    </div>
  );
}
