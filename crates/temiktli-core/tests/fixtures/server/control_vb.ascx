<%@ Control Language="VB" AutoEventWireup="false" CodeBehind="Saludo.ascx.vb" Inherits="Sitio.Saludo" %>
<div class="saludo">
    <h1>Información del año</h1>
    <% If Usuario.EsAdministrador Then %>
    <p>Configuración avanzada: añadir, quitar y señalar.</p>
    <% Else %>
    <p>Sólo lectura para el niño.</p>
    <% End If %>
    <p>Último acceso: <%= Usuario.UltimoAcceso.ToString("d") %></p>
</div>
