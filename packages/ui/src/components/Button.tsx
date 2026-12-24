import type { ComponentPropsWithRef, ReactNode } from "react";

export interface ButtonProps extends ComponentPropsWithRef<"button"> {
  variant?: "default" | "primary" | "ghost" | "danger";
  size?: "sm" | "md" | "icon";
}

export function Button({
  variant = "default",
  size = "md",
  className = "",
  type = "button",
  ...rest
}: ButtonProps) {
  const classes = [
    "e2-btn",
    variant !== "default" ? `e2-btn--${variant}` : "",
    size !== "md" ? `e2-btn--${size}` : "",
    className,
  ]
    .filter(Boolean)
    .join(" ");

  return <button type={type} className={classes} {...rest} />;
}

/**
 * Blur-masked morphing button (Emil Kowalski pattern):
 * crossfades idle and confirmed content with `opacity`, `scale(0.94)`, and `filter: blur(2px)`
 * so the state change reads as a single fluid transformation.
 */
export function MorphButton({
  active,
  idleContent,
  activeContent,
  variant = "default",
  size = "sm",
  onClick,
  disabled,
  className = "",
}: {
  active: boolean;
  idleContent: ReactNode;
  activeContent: ReactNode;
  variant?: ButtonProps["variant"];
  size?: ButtonProps["size"];
  onClick?: () => void;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <Button
      variant={variant}
      size={size}
      onClick={onClick}
      disabled={disabled}
      className={className}
    >
      <span className="e2-morph-label">
        <span className={`e2-morph-slot ${active ? "is-hidden" : "is-visible"}`}>
          {idleContent}
        </span>
        <span className={`e2-morph-slot e2-morph-slot--ok ${active ? "is-visible" : "is-hidden"}`}>
          {activeContent}
        </span>
      </span>
    </Button>
  );
}
