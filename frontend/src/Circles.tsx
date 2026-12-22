import { useState } from "react";

export type Layout = { width: number; height: number; circles: number[][] };
export type Frame = { width: number; height: number; data: string };

export function layout(value: unknown, frame?: Frame): Layout | undefined {
	try {
		const x = typeof value === "string" ? JSON.parse(value) : value;
		if (
			!x ||
			!Number.isInteger(x.width) ||
			!Number.isInteger(x.height) ||
			x.width < 1 ||
			x.height < 1 ||
			(frame && (x.width !== frame.width || x.height !== frame.height)) ||
			!Array.isArray(x.circles) ||
			!x.circles.length ||
			x.circles.length > 32 ||
			!x.circles.every(
				(c: unknown) =>
					Array.isArray(c) &&
					c.length === 3 &&
					c.every(Number.isFinite) &&
					c[0] >= 0 &&
					c[0] < x.width &&
					c[1] >= 0 &&
					c[1] < x.height &&
					c[2] > 0 &&
					c[2] <= Math.min(x.width, x.height) / 2,
			)
		)
			return;
		return x;
	} catch {
		return;
	}
}

export function Circles({
	value,
	frame,
	auto,
	count,
	onChange,
}: {
	value?: Layout;
	frame?: Frame;
	auto?: Layout;
	count: number;
	onChange: (next: Layout | null) => void;
}) {
	const [show, toggle] = useState(true);
	const [drag, start] = useState<number>();
	const match =
		frame &&
		value &&
		frame.width === value.width &&
		frame.height === value.height;
	const change = (i: number, c: number[]) => {
		if (value)
			onChange({
				...value,
				circles: value.circles.map((old, j) => (i === j ? c : old)),
			});
	};
	return (
		<section className="circleEditor">
			<div className="line tools">
				<strong>检测圆环</strong>
				{frame && (
					<span>
						{frame.width} × {frame.height} px
					</span>
				)}
				{auto && (
					<button type="button" onClick={() => onChange(auto)}>
						采用本帧自动定位
					</button>
				)}
				{frame && !value && !auto && count > 0 && count <= 32 && (
					<button
						type="button"
						onClick={() => {
							const { width, height } = frame;
							const pitch = Math.min(width / count, height);
							onChange({
								width,
								height,
								circles: Array.from({ length: count }, (_, i) => [
									Math.round(width - 1 + (2 * i - count + 1) * pitch) / 2,
									(height - 1) / 2,
									Math.round(pitch * 0.38),
								]),
							});
						}}
					>
						手动放置圆环
					</button>
				)}
				{value && (
					<button type="button" onClick={() => onChange(null)}>
						清除固定位置
					</button>
				)}
				{match && (
					<label>
						<input
							type="checkbox"
							checked={show}
							onChange={(e) => toggle(e.target.checked)}
						/>
						显示圆环
					</label>
				)}
			</div>
			{frame && (
				<svg
					role="img"
					aria-label="送检 ROI 与检测圆环"
					viewBox={`0 0 ${frame.width} ${frame.height}`}
					onPointerUp={() => start(undefined)}
					onPointerCancel={() => start(undefined)}
					onPointerMove={(e) => {
						if (drag === undefined || !match) return;
						const matrix = e.currentTarget.getScreenCTM();
						if (!matrix) return;
						const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(
							matrix.inverse(),
						);
						const clamp = (n: number, max: number) =>
							Math.max(0, Math.min(max - 1, Math.round((n - 0.5) * 2) / 2));
						change(drag, [
							clamp(p.x, frame.width),
							clamp(p.y, frame.height),
							value.circles[drag][2],
						]);
					}}
				>
					<title>拖动圆心，使用下方数值微调</title>
					<image
						width={frame.width}
						height={frame.height}
						href={`data:image/png;base64,${frame.data}`}
					/>
					{match &&
						show &&
						value.circles.map(([x, y, r], i) => (
							<g
								// biome-ignore lint/suspicious/noArrayIndexKey: Slot number is fixed during calibration.
								key={i}
								transform={`translate(${x + 0.5} ${y + 0.5})`}
								stroke="#48ffe0"
								fill="transparent"
								onPointerDown={(e) => {
									e.currentTarget.ownerSVGElement?.setPointerCapture(
										e.pointerId,
									);
									start(i);
								}}
							>
								<circle r={r} strokeWidth={0.55} />
								<path d="M-2 0H2 M0 -2V2" strokeWidth={0.5} />
								<text
									x={2}
									y={-2}
									fontSize={4}
									fill="white"
									stroke="#141c23"
									strokeWidth={0.5}
									paintOrder="stroke"
								>
									{i + 1}
								</text>
							</g>
						))}
				</svg>
			)}
			{value?.circles.map((circle, i) => (
				// biome-ignore lint/suspicious/noArrayIndexKey: Slot number is fixed during calibration.
				<div className="line tools" key={i}>
					<strong>#{i + 1}</strong>
					{["圆心 X", "圆心 Y", "半径"].map((label, j) => (
						<label key={label}>
							{label}
							<input
								type="number"
								required
								step="0.01"
								min={j === 2 ? 1 : 0}
								max={
									[
										value.width - 1,
										value.height - 1,
										Math.min(value.width, value.height) / 2,
									][j]
								}
								value={Number.isFinite(circle[j]) ? circle[j] : ""}
								onChange={(e) => {
									const next = circle.slice();
									next[j] = e.target.valueAsNumber;
									change(i, next);
								}}
							/>
							{[-0.5, 0.5].map((step) => (
								<button
									key={step}
									type="button"
									aria-label={`圆环 ${i + 1} ${label} ${step}`}
									onClick={() => {
										const next = circle.slice();
										next[j] = Math.round(((next[j] || 0) + step) * 100) / 100;
										change(i, next);
									}}
								>
									{step > 0 ? "+" : "−"}
								</button>
							))}
						</label>
					))}
				</div>
			))}
			<small>
				{frame && value && !match
					? "选区尺寸已变化，请重新定位。"
					: value
						? "拖动圆心或按 ± 微调 0.5 px。保存参数后重新测试以更新指标。"
						: "未固定。首次有效检测自动定位，单帧测试后可微调并保存。"}
			</small>
		</section>
	);
}
