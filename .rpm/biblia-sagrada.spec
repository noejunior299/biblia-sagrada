%define __spec_install_post %{nil}
%define __os_install_post %{_dbpath}/brp-compress
%define debug_package %{nil}

Name: biblia-sagrada
Summary: Bíblia Sagrada King James em Português — aplicativo desktop offline em Rust
Version: @@VERSION@@
Release: @@RELEASE@@%{?dist}
License: MIT
Group: Applications/System
Source0: %{name}-%{version}.tar.gz
Requires: libX11, libxkbcommon, libwayland, alsa-lib, gtk3

BuildRoot: %{_tmppath}/%{name}-%{version}-%{release}-root

%description
%{summary}

%prep
%setup -q

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}
cp -a * %{buildroot}

%clean
rm -rf %{buildroot}

%files
%defattr(-,root,root,-)
%{_bindir}/*
%{_datadir}/applications/biblia-sagrada.desktop
%{_datadir}/icons/hicolor/48x48/apps/biblia-sagrada.png
%{_datadir}/icons/hicolor/128x128/apps/biblia-sagrada.png
%{_datadir}/icons/hicolor/256x256/apps/biblia-sagrada.png
%{_datadir}/icons/hicolor/scalable/apps/biblia-sagrada.svg
