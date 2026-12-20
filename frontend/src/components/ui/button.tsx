import { cva, type VariantProps } from "class-variance-authority";
import { clsx } from "clsx";
import { twMerge } from "tailwind-merge";
import type { ComponentProps } from "react";
const variants = cva(
	"inline-flex items-center justify-center transition-colors disabled:pointer-events-none",
	{
		variants: {
			variant: { default: "", primary: "primary" },
			size: { default: "", icon: "size-9 p-0" },
		},
		defaultVariants: { variant: "default", size: "default" },
	},
);
export function Button({
	className,
	type = "button",
	size,
	variant,
	...props
}: ComponentProps<"button"> & VariantProps<typeof variants>) {
	return (
		<button
			type={type}
			className={twMerge(clsx(variants({ size, variant }), className))}
			{...props}
		/>
	);
}
