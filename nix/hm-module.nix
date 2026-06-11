# Home-manager module for SitRep speech-to-text
#
# Provides a systemd user service for autostart.
# Usage: imports = [ sitrep.homeManagerModules.default ];
#        services.sitrep.enable = true;
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.sitrep;
in
{
  options.services.sitrep = {
    enable = lib.mkEnableOption "SitRep speech-to-text user service";

    package = lib.mkOption {
      type = lib.types.package;
      defaultText = lib.literalExpression "sitrep.packages.\${system}.sitrep";
      description = "The SitRep package to use.";
    };
  };

  config = lib.mkIf cfg.enable {
    systemd.user.services.sitrep = {
      Unit = {
        Description = "SitRep speech-to-text";
        After = [ "graphical-session.target" ];
        PartOf = [ "graphical-session.target" ];
      };
      Service = {
        ExecStart = "${cfg.package}/bin/sitrep";
        Restart = "on-failure";
        RestartSec = 5;
      };
      Install.WantedBy = [ "graphical-session.target" ];
    };
  };
}
