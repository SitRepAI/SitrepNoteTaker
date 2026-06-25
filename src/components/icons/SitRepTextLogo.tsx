import React from "react";

// Brand name rendered inside the logo. Kept as a constant (not an inline JSX
// literal) so it is not treated as translatable UI copy by i18next lint rules.
const BRAND_NAME = "SitRep";

const SitRepTextLogo = ({
  width,
  height,
  className,
}: {
  width?: number;
  height?: number;
  className?: string;
}) => {
  return (
    <svg
      width={width}
      height={height}
      className={className}
      viewBox="0 0 930 328"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
    >
      <text
        x="465"
        y="164"
        textAnchor="middle"
        dominantBaseline="central"
        fontFamily="inherit"
        fontWeight="800"
        fontSize="220"
        className="logo-primary"
        style={{ fill: "currentColor" }}
      >
        {BRAND_NAME}
      </text>
    </svg>
  );
};

export default SitRepTextLogo;
