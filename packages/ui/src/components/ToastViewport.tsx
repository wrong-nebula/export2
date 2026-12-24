import type { ToastItem } from "../behaviors/useToastQueue";
import { Button } from "./Button";

export function ToastViewport({
  items,
  onDismiss,
  onPauseChange,
}: {
  items: ToastItem[];
  onDismiss: (id: string) => void;
  onPauseChange: (paused: boolean) => void;
}) {
  return (
    <div
      className="e2-toast-viewport"
      role="status"
      aria-live="polite"
      onMouseEnter={() => onPauseChange(true)}
      onMouseLeave={() => onPauseChange(false)}
    >
      {items.map((item) => (
        <div key={item.id} className={`e2-toast e2-toast--${item.tone}`}>
          <span>{item.text}</span>
          {item.actionLabel && item.onAction && (
            <Button
              size="sm"
              onClick={() => {
                item.onAction?.();
                onDismiss(item.id);
              }}
            >
              {item.actionLabel}
            </Button>
          )}
        </div>
      ))}
    </div>
  );
}
