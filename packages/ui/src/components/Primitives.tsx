import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode } from "react";

export function Badge({
  children,
  tone = "neutral",
  className = "",
}: {
  children: ReactNode;
  tone?: "neutral" | "accent" | "ok" | "danger";
  className?: string;
}) {
  return (
    <span className={`e2-badge e2-badge--${tone} ${className}`.trim()}>
      {children}
    </span>
  );
}

export function Kbd({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <kbd className={`e2-kbd ${className}`.trim()}>{children}</kbd>;
}

export interface PillProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  muted?: boolean;
  mono?: boolean;
  swatch?: string;
}

export function Pill({
  muted = false,
  mono = false,
  swatch,
  className = "",
  type = "button",
  children,
  ...rest
}: PillProps) {
  return (
    <button
      type={type}
      className={[
        "e2-pill",
        muted ? "is-muted" : "",
        mono ? "e2-mono" : "",
        className,
      ]
        .filter(Boolean)
        .join(" ")}
      {...rest}
    >
      {swatch && <span className="e2-swatch-dot" style={{ background: swatch }} />}
      {children}
    </button>
  );
}

export interface InputProps extends InputHTMLAttributes<HTMLInputElement> {
  mono?: boolean;
  numeric?: boolean;
}

export function Input({
  mono = false,
  numeric = false,
  className = "",
  ...rest
}: InputProps) {
  return (
    <input
      className={["e2-input", mono ? "e2-mono" : "", numeric ? "e2-num" : "", className]
        .filter(Boolean)
        .join(" ")}
      {...rest}
    />
  );
}
